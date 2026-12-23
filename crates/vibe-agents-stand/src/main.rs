#![deny(unsafe_code)]
use vibe_agents_stand::{DEFAULT_DIR, Stand};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut dir = DEFAULT_DIR.to_owned();
    let mut scale = 1.;
    let mut cli = String::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--control" => {
                let secs = args.next().ok_or("missing interval")?.parse()?;
                vibe_agents_stand::coexistence::monitor(
                    std::path::Path::new(&std::env::var_os("HOME").ok_or("no home")?),
                    std::time::Duration::from_secs(secs),
                )?;
                return Ok(());
            }
            "--dir" => dir = args.next().ok_or("missing directory")?,
            "--time-scale" => scale = args.next().ok_or("missing scale")?.parse()?,
            "--cli" => cli = args.next().ok_or("missing CLI")?,
            _ => {
                println!(
                    "vibe-agents-stand [--dir scenarios] [--time-scale 1] [--cli name]\nRead the local credential on stdout via a private pipe; send stats or quit on stdin."
                );
                return Ok(());
            }
        }
    }
    let stand = Stand::start(dir, scale, &cli)?;
    println!("http://{} {}", stand.address, stand.token());
    for line in std::io::stdin().lines() {
        match line?.as_str() {
            "quit" => break,
            "stats" => {
                let log = stand.transcript();
                println!(
                    "{}",
                    serde_json::to_string(
                        &log.iter()
                            .map(|x| (&x.path, x.status, &x.unsupported))
                            .collect::<Vec<_>>()
                    )?
                )
            }
            _ => {}
        }
    }
    Ok(())
}
