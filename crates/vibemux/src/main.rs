#![deny(unsafe_code)]

fn main() -> std::process::ExitCode {
    match vibemux::output::cli::run(std::env::args().skip(1).collect()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vibemux: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
