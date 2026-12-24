// HTTPS transport for Geoapify and web search, and the boot-scoped clock for
// the Geoapify request ledger.
#include <curl/curl.h>
#include <sys/sysctl.h>

#include <algorithm>
#include <chrono>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>

namespace {
struct HttpsResponse {
    unsigned char* body;
    size_t capacity;
    size_t length = 0;
    long retry_seconds = -1;
};

size_t https_body(char* data, size_t size, size_t count, void* context) {
    auto& response = *static_cast<HttpsResponse*>(context);
    if (size && count > (response.capacity - response.length) / size) {
        return 0;
    }
    const auto bytes = size * count;
    std::memcpy(response.body + response.length, data, bytes);
    response.length += bytes;
    return bytes;
}

size_t https_header(char* data, size_t size, size_t count, void* context) {
    auto& response = *static_cast<HttpsResponse*>(context);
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

// Sends one GET, or a POST when `post` is given. `headers` holds one header per
// line. `sent` stays 0 when no request left this Mac.
extern "C" long https_send(const char* url, const char* headers, const char* post, long timeout_ms,
    unsigned char* body, size_t capacity, size_t* length, long* retry_seconds, long* sent) {
    auto curl = std::unique_ptr<CURL, decltype(&curl_easy_cleanup)>(curl_easy_init(), curl_easy_cleanup);
    if (!curl) {
        return -1;
    }
    HttpsResponse response{body, capacity};
    curl_slist* lines = nullptr;
    for (std::string_view rest(headers); !rest.empty();) {
        const auto end = std::min(rest.find('\n'), rest.size());
        auto* longer = curl_slist_append(lines, std::string(rest.substr(0, end)).c_str());
        if (!longer) {
            curl_slist_free_all(lines);
            return -1;
        }
        lines = longer;
        rest.remove_prefix(std::min(end + 1, rest.size()));
    }
    const std::unique_ptr<curl_slist, decltype(&curl_slist_free_all)> owned(lines, curl_slist_free_all);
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
        && set(CURLOPT_TIMEOUT_MS, timeout_ms)
        && set(CURLOPT_ACCEPT_ENCODING, "")
        && set(CURLOPT_HTTPHEADER, lines)
        && (!post || set(CURLOPT_POSTFIELDS, post))
        && set(CURLOPT_WRITEFUNCTION, https_body)
        && set(CURLOPT_WRITEDATA, &response)
        && set(CURLOPT_HEADERFUNCTION, https_header)
        && set(CURLOPT_HEADERDATA, &response))) {
        return -1;
    }
    const auto result = curl_easy_perform(curl.get());
    long status = 0;
    curl_easy_getinfo(curl.get(), CURLINFO_RESPONSE_CODE, &status);
    // The request size stays 0 when no reply arrives. This time is set once the
    // connection is ready and the request starts.
    curl_off_t started = 0;
    curl_easy_getinfo(curl.get(), CURLINFO_PRETRANSFER_TIME_T, &started);
    *sent = started > 0;
    *length = response.length;
    *retry_seconds = response.retry_seconds;
    // A truncated or oversized success is unusable. An HTTP rejection or
    // throttle still carries a valid status and may include a retry delay.
    if (result == CURLE_WRITE_ERROR && status == 200) {
        return 413;
    }
    if (result != CURLE_OK && status < 400) {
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
