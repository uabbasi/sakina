use clap::Parser;
use sakina_receivers::{backup::Store, listen};
use std::{env, path::PathBuf};
#[derive(Parser)]
struct Args {
    #[arg(long)]
    dev_login: Option<String>,
}
fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let data = match env::var_os("DAYBOOK_DATA") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(env::var("HOME")?).join(".local/share/daybook"),
    };
    let store = Store::new(data, args.dev_login)?;
    let listener = listen(
        env::var("DAYBOOK_PORT")
            .unwrap_or_else(|_| "8787".into())
            .parse()?,
    )?;
    println!("Listening on {}", listener.local_addr()?);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Ok((stream, _)) = listener.accept() {
                    let _ = store.serve(stream);
                }
            });
        }
    });
    anyhow::bail!("Backup listener stopped")
}
