/// Sends every pthread key call linked into the program to fundacad-android-keys, Rust's std and the C++ library included.
fn wrap_android_keys() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    for call in ["pthread_key_create", "pthread_key_delete", "pthread_getspecific", "pthread_setspecific"] {
        println!("cargo:rustc-link-arg-bins=-Wl,--wrap={call}");
    }
}
