fn main() {
    let (s, r) = glib::MainContext::channel::<i32>(glib::Priority::DEFAULT);
    fn check_sync<T: Sync>() {}
    check_sync::<glib::Sender<i32>>();
}
