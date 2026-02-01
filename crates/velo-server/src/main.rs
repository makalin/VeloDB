//! VeloDB server — start the database server.

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;
use velo_core::VeloServer;

#[derive(Parser)]
#[command(name = "velo-server")]
#[command(about = "VeloDB server - zero-latency relational engine")]
struct Args {
    #[arg(long, default_value = "standalone")]
    mode: String,

    #[arg(long, short, default_value = "/tmp/velo")]
    data: String,

    #[arg(long, short, default_value = "0.0.0.0:9000")]
    bind: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();
    let args = Args::parse();
    let server = VeloServer::bind(&args.bind, &args.data).await?;
    server.run().await?;
    Ok(())
}
