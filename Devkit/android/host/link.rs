pub fn main() {
    println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libloomhost.so");
    for name in ["pthread_key_create", "pthread_key_delete", "pthread_getspecific", "pthread_setspecific"] {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--wrap={name}");
    }
}
