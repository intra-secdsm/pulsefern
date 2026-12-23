// Release builds on Windows should not open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Counts heap use inside the audio callback; see `pf-rtcheck`.
#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

fn main() {
    let open = std::env::args_os().nth(1).map(Into::into);
    if let Err(e) = pf_ui::run(open) {
        eprintln!("Pulsefern could not start: {e}");
        std::process::exit(1);
    }
}
