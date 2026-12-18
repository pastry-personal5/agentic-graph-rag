#include <arpa/inet.h>
#include <curl/curl.h>
#include <fcntl.h>
#include <libproc.h>
#include <netinet/in.h>
#include <sys/acl.h>
#include <sys/proc_info.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <unistd.h>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>
#include <thread>
#include <type_traits>
#include <vector>

namespace {
using namespace std::chrono_literals;

bool owner_process(int pid, proc_bsdinfo& info) {
    return proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, sizeof(info)) == sizeof(info)
        && info.pbi_uid == geteuid() && info.pbi_ruid == geteuid()
        && info.pbi_svuid == geteuid();
}

bool neo4j_process(int pid, std::string_view home, std::string_view config) {
    int mib[] = {CTL_KERN, KERN_PROCARGS2, pid};
    // Bound the process argument read. An incomplete result cannot prove identity.
    std::vector<char> buffer(256 * 1024);
    size_t size = buffer.size();
    if (sysctl(mib, 3, buffer.data(), &size, nullptr, 0) || size < sizeof(int)) {
        return false;
    }
    int argc = 0;
    std::memcpy(&argc, buffer.data(), sizeof(argc));
    const char* end = buffer.data() + size;
    const char* cursor = std::find(buffer.data() + sizeof(int), buffer.data() + size, '\0');
    while (cursor != end && *cursor == '\0') {
        ++cursor;
    }
    bool entry = false;
    bool found_home = false;
    bool found_config = false;
    bool classpath = false;
    bool next_is_classpath = false;
    for (int index = 0; index < argc && cursor != end; ++index) {
        const char* stop = std::find(cursor, end, '\0');
        const std::string_view arg(cursor, stop - cursor);
        if (next_is_classpath) {
            classpath = arg.find(std::string(home) + "/lib/") != std::string_view::npos;
        }
        next_is_classpath = arg == "-cp" || arg == "-classpath" || arg == "--class-path";
        entry |= arg == "org.neo4j.server.Neo4jCommunity";
        found_home |= arg == "--home-dir=" + std::string(home);
        found_config |= arg == "--config-dir=" + std::string(config);
        cursor = stop == end ? end : stop + 1;
    }
    return entry && found_home && found_config && classpath;
}

bool accepted_socket(int pid, sockaddr_in local, sockaddr_in peer,
    std::string_view lock_path, std::string_view log_path) {
    const int bytes = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, nullptr, 0);
    if (bytes <= 0 || bytes > 4 * 1024 * 1024) {
        return false;
    }
    std::vector<proc_fdinfo> descriptors(bytes / sizeof(proc_fdinfo) + 64);
    const int count = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, descriptors.data(),
        static_cast<int>(descriptors.size() * sizeof(proc_fdinfo)));
    if (count < 0 || static_cast<size_t>(count) > descriptors.size() * sizeof(proc_fdinfo)) {
        return false;
    }
    constexpr std::string_view store_lock = "/databases/store_lock";
    const auto data_path = lock_path.substr(0, lock_path.size() - store_lock.size());
    const auto transactions = std::string(data_path) + "/transactions/";
    const auto log_directory = log_path.substr(0, log_path.rfind('/') + 1);
    bool accepted = false, data_open = false, log_open = false, transactions_open = false;
    for (int i = 0; i < count / static_cast<int>(sizeof(proc_fdinfo)); ++i) {
        if (descriptors[i].proc_fdtype == PROX_FDTYPE_VNODE) {
            vnode_fdinfowithpath vnode{};
            if (proc_pidfdinfo(pid, descriptors[i].proc_fd, PROC_PIDFDVNODEPATHINFO,
                    &vnode, sizeof(vnode)) == sizeof(vnode)) {
                const std::string_view path(vnode.pvip.vip_path,
                    strnlen(vnode.pvip.vip_path, sizeof(vnode.pvip.vip_path)));
                data_open |= path == lock_path;
                log_open |= path == log_path;
                const auto name = path.substr(path.rfind('/') + 1);
                if (name.find("neostore.transaction.db.") == 0
                        || name.find("checkpoint.") == 0) {
                    if (path.substr(0, transactions.size()) != transactions) {
                        return false;
                    }
                    transactions_open = true;
                }
                if ((name == "debug.log" || name == "neo4j.log" || name == "security.log"
                        || name == "query.log" || name == "http.log")
                        && path.substr(0, log_directory.size()) != log_directory) {
                    return false;
                }
            }
        }
        if (descriptors[i].proc_fdtype != PROX_FDTYPE_SOCKET || accepted) {
            continue;
        }
        socket_fdinfo info{};
        if (proc_pidfdinfo(pid, descriptors[i].proc_fd, PROC_PIDFDSOCKETINFO,
                &info, sizeof(info)) != sizeof(info) || info.psi.soi_kind != SOCKINFO_TCP) {
            continue;
        }
        const auto& socket = info.psi.soi_proto.pri_tcp;
        const auto& address = socket.tcpsi_ini;
        // Java may accept IPv4 on a dual-stack socket. Darwin stores the IPv4
        // part of either representation in the final four address bytes.
        if (socket.tcpsi_state == TSI_S_ESTABLISHED
                && address.insi_lport == peer.sin_port && address.insi_fport == local.sin_port
                && address.insi_laddr.ina_46.i46a_addr4.s_addr == peer.sin_addr.s_addr
                && address.insi_faddr.ina_46.i46a_addr4.s_addr == local.sin_addr.s_addr
                && (address.insi_vflag & INI_IPV4)) {
            accepted = true;
        }
    }
    return accepted && data_open && log_open && transactions_open;
}

bool verified_peer(int fd, int pid, const char* home, const char* config,
    const char* lock_path, const char* log_path, int port) {
    sockaddr_in local{};
    sockaddr_in peer{};
    socklen_t local_size = sizeof(local), peer_size = sizeof(peer);
    if (getsockname(fd, reinterpret_cast<sockaddr*>(&local), &local_size)
            || getpeername(fd, reinterpret_cast<sockaddr*>(&peer), &peer_size)
            || local.sin_family != AF_INET || peer.sin_family != AF_INET
            || (ntohl(local.sin_addr.s_addr) >> 24) != 127
            || (ntohl(peer.sin_addr.s_addr) >> 24) != 127
            || ntohs(peer.sin_port) != port) {
        return false;
    }
    proc_bsdinfo original{};
    if (!owner_process(pid, original) || !neo4j_process(pid, home, config)) {
        return false;
    }
    const auto deadline = std::chrono::steady_clock::now() + 500ms;
    do {
        if (accepted_socket(pid, local, peer, lock_path, log_path)) {
            proc_bsdinfo current{};
            return owner_process(pid, current)
                && original.pbi_start_tvsec == current.pbi_start_tvsec
                && original.pbi_start_tvusec == current.pbi_start_tvusec;
        }
        std::this_thread::sleep_for(10ms);
    } while (std::chrono::steady_clock::now() < deadline);
    return false;
}

struct Transfer {
    int fd;
    CURL* handle;
    std::string_view pinned_pem;
    char* response;
    size_t capacity;
    size_t length = 0;
    bool pin_failed = false;
};

curl_socket_t supply_socket(void* data, curlsocktype purpose, curl_sockaddr*) {
    auto& transfer = *static_cast<Transfer*>(data);
    if (purpose != CURLSOCKTYPE_IPCXN || transfer.fd < 0) {
        return CURL_SOCKET_BAD;
    }
    const int fd = transfer.fd;
    transfer.fd = -1; // curl now owns it. No alternate socket can be opened.
    return fd;
}

int connected_socket(void*, curl_socket_t, curlsocktype) {
    return CURL_SOCKOPT_ALREADY_CONNECTED;
}

size_t receive(char* bytes, size_t size, size_t count, void* data) {
    auto& transfer = *static_cast<Transfer*>(data);
    const size_t length = size * count;
    if (length > transfer.capacity - transfer.length) {
        return 0;
    }
    std::memcpy(transfer.response + transfer.length, bytes, length);
    transfer.length += length;
    return length;
}

std::string pem_body(std::string_view pem) {
    constexpr std::string_view prefix = "-----BEGIN CERTIFICATE-----";
    constexpr std::string_view suffix = "-----END CERTIFICATE-----";
    const auto start = pem.find(prefix);
    if (start == std::string_view::npos) {
        return {};
    }
    pem.remove_prefix(start + prefix.size());
    const auto end = pem.find(suffix);
    if (end == std::string_view::npos) {
        return {};
    }
    std::string body;
    for (char ch : pem.substr(0, end)) {
        if (ch != '\r' && ch != '\n' && ch != ' ' && ch != '\t') {
            body += ch;
        }
    }
    return body;
}

int verify_pin(void* data, char*, char*, int, int) {
    auto& transfer = *static_cast<Transfer*>(data);
    curl_certinfo* certs = nullptr;
    const auto expected = pem_body(transfer.pinned_pem);
    if (!expected.empty()
            && curl_easy_getinfo(transfer.handle, CURLINFO_CERTINFO, &certs) == CURLE_OK
            && certs && certs->num_of_certs > 0) {
        for (auto* entry = certs->certinfo[0]; entry; entry = entry->next) {
            const std::string_view field(entry->data);
            if (field.substr(0, 5) == "Cert:" && pem_body(field.substr(5)) == expected) {
                return CURL_PREREQFUNC_OK;
            }
        }
    }
    transfer.pin_failed = true;
    return CURL_PREREQFUNC_ABORT;
}

} // namespace

extern "C" int library_http(int fd, int pid, const char* home, const char* config,
    const char* lock_path, const char* log_path, int port, const char* method, const char* url, long timeout_ms,
    const char* cert, const char* statement, const char* username,
    const char* password, char* response, size_t capacity, size_t* length) {
    if (!verified_peer(fd, pid, home, config, lock_path, log_path, port)) {
        close(fd);
        return -1;
    }
    static const auto initialized = [] {
        // Secure Transport does not expose the leaf via CURLINFO_CERTINFO.
        curl_global_sslset(CURLSSLBACKEND_NONE, "libressl", nullptr);
        return curl_global_init(CURL_GLOBAL_DEFAULT);
    }();
    if (initialized != CURLE_OK) {
        close(fd);
        return -2;
    }
    std::unique_ptr<CURL, decltype(&curl_easy_cleanup)> handle(curl_easy_init(), curl_easy_cleanup);
    if (!handle) {
        close(fd);
        return -2;
    }
    Transfer transfer{fd, handle.get(), cert ? cert : "", response, capacity};
    std::unique_ptr<curl_slist, decltype(&curl_slist_free_all)> headers(
        curl_slist_append(nullptr, "Content-Type: application/json"), curl_slist_free_all);
    long status = 0;
    const auto set = [&handle](auto option, auto value) {
        return curl_easy_setopt(handle.get(), option, value) == CURLE_OK;
    };
    bool configured = headers
        && set(CURLOPT_URL, url) && set(CURLOPT_PROXY, "")
        && set(CURLOPT_FOLLOWLOCATION, 0L) && set(CURLOPT_PROTOCOLS_STR, cert ? "https" : "http")
        && set(CURLOPT_NOSIGNAL, 1L) && set(CURLOPT_TIMEOUT_MS, timeout_ms)
        && set(CURLOPT_HTTP_VERSION, static_cast<long>(CURL_HTTP_VERSION_1_1))
        && set(CURLOPT_OPENSOCKETFUNCTION, supply_socket) && set(CURLOPT_OPENSOCKETDATA, &transfer)
        && set(CURLOPT_SOCKOPTFUNCTION, connected_socket)
        && set(CURLOPT_WRITEFUNCTION, receive) && set(CURLOPT_WRITEDATA, &transfer)
        && set(CURLOPT_HTTPHEADER, headers.get()) && set(CURLOPT_POSTFIELDS, statement)
        && set(CURLOPT_CUSTOMREQUEST, method);
    if (cert) {
        // The complete configured leaf is the trust anchor. Verify it after
        // the TLS handshake and before libcurl can send any HTTP request.
        configured = configured && set(CURLOPT_SSL_VERIFYPEER, 0L)
            && set(CURLOPT_SSL_VERIFYHOST, 0L) && set(CURLOPT_CERTINFO, 1L)
            && set(CURLOPT_SSLVERSION, static_cast<long>(CURL_SSLVERSION_TLSv1_2))
            && set(CURLOPT_PREREQFUNCTION, verify_pin) && set(CURLOPT_PREREQDATA, &transfer);
    }
    if (password) {
        configured = configured && set(CURLOPT_HTTPAUTH, static_cast<long>(CURLAUTH_BASIC))
            && set(CURLOPT_USERNAME, username) && set(CURLOPT_PASSWORD, password);
    }
    if (configured && curl_easy_perform(handle.get()) == CURLE_OK) {
        curl_easy_getinfo(handle.get(), CURLINFO_RESPONSE_CODE, &status);
    }
    handle.reset();
    if (transfer.fd >= 0) {
        close(transfer.fd);
    }
    *length = transfer.length;
    return transfer.pin_failed ? -3 : (status ? static_cast<int>(status) : -2);
}

extern "C" bool library_no_allow_acl(const char* path) {
    errno = 0;
    auto acl = acl_get_link_np(path, ACL_TYPE_EXTENDED);
    if (!acl) {
        return errno == ENOENT || errno == ENOATTR;
    }
    acl_entry_t entry;
    int result = acl_get_entry(acl, ACL_FIRST_ENTRY, &entry);
    while (result == 0) {
        acl_tag_t tag;
        if (acl_get_tag_type(entry, &tag) || tag != ACL_EXTENDED_DENY) {
            acl_free(acl);
            return false;
        }
        result = acl_get_entry(acl, ACL_NEXT_ENTRY, &entry);
    }
    const bool finished = errno == EINVAL || result == 1;
    acl_free(acl);
    return finished;
}

namespace {
struct GeoapifyResponse {
    unsigned char* body;
    size_t capacity;
    size_t length = 0;
    long retry_seconds = -1;
};

size_t geoapify_body(char* data, size_t size, size_t count, void* context) {
    auto& response = *static_cast<GeoapifyResponse*>(context);
    if (size && count > (response.capacity - response.length) / size) {
        return 0;
    }
    const auto bytes = size * count;
    std::memcpy(response.body + response.length, data, bytes);
    response.length += bytes;
    return bytes;
}

size_t geoapify_header(char* data, size_t size, size_t count, void* context) {
    auto& response = *static_cast<GeoapifyResponse*>(context);
    std::string_view line(data, size * count);
    if (line.substr(0, 5) == "HTTP/") {
        response.retry_seconds = -1;
    }
    constexpr std::string_view name = "retry-after:";
    if (line.size() >= name.size() && std::equal(name.begin(), name.end(), line.begin(),
            [](char a, char b) { return a == b || (a >= 'a' && a <= 'z' && a - 'a' + 'A' == b); })) {
        const auto first = line.find_first_not_of(" \t", name.size());
        const auto last = line.find_last_not_of(" \t\r\n");
        if (first != line.npos && last >= first) {
            const auto value = line.substr(first, last - first + 1);
            if (value.size() <= 9 && std::all_of(value.begin(), value.end(),
                    [](char digit) { return digit >= '0' && digit <= '9'; })) {
                long seconds = 0;
                for (char digit : value) {
                    seconds = seconds * 10 + digit - '0';
                }
                response.retry_seconds = seconds;
            } else {
                const auto date = curl_getdate(std::string(value).c_str(), nullptr);
                if (date >= 0) {
                    const auto now = std::chrono::system_clock::to_time_t(std::chrono::system_clock::now());
                    response.retry_seconds = std::max<long>(0, date - now);
                }
            }
        }
    }
    return size * count;
}
}

extern "C" long geoapify_get(const char* url, unsigned char* body, size_t capacity,
    size_t* length, long* retry_seconds) {
    auto curl = std::unique_ptr<CURL, decltype(&curl_easy_cleanup)>(curl_easy_init(), curl_easy_cleanup);
    if (!curl) {
        return -1;
    }
    GeoapifyResponse response{body, capacity};
    auto set = [&](CURLoption option, auto value) {
        return curl_easy_setopt(curl.get(), option, value) == CURLE_OK;
    };
    if (!(set(CURLOPT_URL, url)
        && set(CURLOPT_PROXY, "")
        && set(CURLOPT_NOSIGNAL, 1L)
        && set(CURLOPT_FOLLOWLOCATION, 0L)
        && set(CURLOPT_SSL_VERIFYPEER, 1L)
        && set(CURLOPT_SSL_VERIFYHOST, 2L)
        && set(CURLOPT_CONNECTTIMEOUT_MS, 3000L)
        && set(CURLOPT_TIMEOUT_MS, 6000L)
        && set(CURLOPT_ACCEPT_ENCODING, "")
        && set(CURLOPT_WRITEFUNCTION, geoapify_body)
        && set(CURLOPT_WRITEDATA, &response)
        && set(CURLOPT_HEADERFUNCTION, geoapify_header)
        && set(CURLOPT_HEADERDATA, &response))) {
        return -1;
    }
    const auto result = curl_easy_perform(curl.get());
    long status = 0;
    curl_easy_getinfo(curl.get(), CURLINFO_RESPONSE_CODE, &status);
    *length = response.length;
    *retry_seconds = response.retry_seconds;
    // A truncated or oversized success is unusable. An HTTP rejection or
    // throttle still carries a valid status and may include a retry delay.
    if (result != CURLE_OK && status != 401 && status != 403
            && status != 429 && status != 503) {
        return 0;
    }
    return status;
}

extern "C" long long geoapify_clock(char* boot, size_t capacity) {
    size_t length = capacity;
    if (sysctlbyname("kern.bootsessionuuid", boot, &length, nullptr, 0)
            || !length || length > capacity || boot[length - 1] != '\0') {
        return -1;
    }
    return std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::steady_clock::now().time_since_epoch()).count();
}
