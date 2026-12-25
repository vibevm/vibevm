#![deny(unsafe_code)]
use vibe_agents_stand::{DEFAULT_DIR, Stand};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut dir = DEFAULT_DIR.to_owned();
    let mut scale = 1.;
    let mut cli = String::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            #[cfg(target_os = "linux")]
            "--pty" => {
                let cli = args.next().ok_or("missing client")?;
                let slug = args.next().ok_or("missing scenario")?;
                let mut limits = vibe_agents_stand::verify::Limits {
                    stall_threshold_ms: 1200,
                    run_deadline_ms: 5000,
                };
                let mut live = false;
                while let Some(flag) = args.next() {
                    match flag.as_str() {
                        "--live" => live = true,
                        "--stall-ms" => {
                            limits.stall_threshold_ms =
                                args.next().ok_or("missing stall")?.parse()?
                        }
                        "--deadline-ms" => {
                            limits.run_deadline_ms =
                                args.next().ok_or("missing deadline")?.parse()?
                        }
                        _ => return Err("invalid flag".into()),
                    }
                }
                vibe_agents_stand::pty_driver::run(&cli, &slug, live, limits)?;
                return Ok(());
            }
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
                    "vibe-agents-stand [--dir scenarios] [--time-scale 1] [--cli name]\nLinux: --pty CLIENT SCENARIO [--live] [--stall-ms 1200] [--deadline-ms 5000] or --control SECONDS (wait for ready, then send done after suite).\nRead the local credential on stdout via a private pipe; send stats or quit on stdin."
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
