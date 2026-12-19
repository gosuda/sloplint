int add(int a, int b) { return a + b; }
int f() { return add(1, 2); }
namespace local {
void *dlsym(void *handle, const char *) { return handle; }
void *find(void *handle, const char *name) { return dlsym(handle, name); }
}
namespace storage::private_api {
void *dlsym(void *handle, const char *) { return handle; }
}
namespace storage {
namespace private_api {
void *lookup(void *handle, const char *name) { return dlsym(handle, name); }
}
}
