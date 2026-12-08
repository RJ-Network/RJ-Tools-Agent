// No console window in release builds (the test harness build keeps piped stdio working either way).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    rj_tools_lib::run()
}
