#include <errno.h>
#include <stdbool.h>
#include <sys/acl.h>

// Accept a path with no ACL or only deny entries, which cannot widen owner-only access.
bool platform_no_allow_acl(const char* path) {
    errno = 0;
    acl_t acl = acl_get_link_np(path, ACL_TYPE_EXTENDED);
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
