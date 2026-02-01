//! velo-status — check server liveness and basic info.

use anyhow::Result;
use clap::Parser;
use velo_core::protocol::{send_request, Request, Response};

#[derive(Parser)]
#[command(name = "velo-status")]
#[command(about = "Check VeloDB server status")]
struct Args {
    #[arg(default_value = "localhost")]
    host: String,

    #[arg(short, long, default_value = "9000")]
    port: u16,

    /// List tables (count and names)
    #[arg(short, long)]
    tables: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let addr = format!("{}:{}", args.host, args.port);
    let mut stream = tokio::net::TcpStream::connect(&addr).await?;

    let resp = send_request(&mut stream, &Request::Ping).await?;
    match resp {
        Response::Pong => println!("OK\t{}", addr),
        Response::Error { message } => anyhow::bail!("Error: {}", message),
        _ => anyhow::bail!("Unexpected response"),
    }

    if args.tables {
        let resp = send_request(&mut stream, &Request::ListTables).await?;
        match resp {
            Response::TableList(t) => {
                println!("tables\t{}", t.len());
                for name in t {
                    println!("  {}", name);
                }
            }
            Response::Error { message } => eprintln!("ListTables error: {}", message),
            _ => {}
        }
    }

    Ok(())
}
