//! VeloDB CLI — connect and run SQL.

use anyhow::Result;
use clap::Parser;
use velo_core::protocol::{send_request, Request, Response};

#[derive(Parser)]
#[command(name = "velo-cli")]
#[command(about = "VeloDB CLI client")]
struct Args {
    #[arg(default_value = "localhost")]
    host: String,

    #[arg(short, long, default_value = "9000")]
    port: u16,

    #[arg(short, long)]
    query: Option<String>,

    /// Run interactive REPL (default when no -q)
    #[arg(short, long)]
    interactive: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    let addr = format!("{}:{}", args.host, args.port);
    let mut stream = tokio::net::TcpStream::connect(&addr).await?;

    if let Some(sql) = args.query {
        run_query(&mut stream, &sql).await?;
        return Ok(());
    }

    // Interactive: ping first, then REPL
    let resp = send_request(&mut stream, &Request::Ping).await?;
    match resp {
        Response::Pong => println!("Connected to {}. Type \\? for help.", addr),
        Response::Error { message } => anyhow::bail!("Error: {}", message),
        _ => {}
    }

    run_repl(&mut stream).await?;
    Ok(())
}

async fn run_query(stream: &mut tokio::net::TcpStream, sql: &str) -> Result<()> {
    let resp = send_request(stream, &Request::Query { sql: sql.to_string() }).await?;
    print_response(&resp)?;
    Ok(())
}

fn print_response(resp: &Response) -> Result<()> {
    match resp {
        Response::Result(r) => {
            println!("{}", r.columns.join("\t"));
            for row in &r.rows {
                println!("{}", row.join("\t"));
            }
        }
        Response::TableList(tables) => {
            for t in tables {
                println!("{}", t);
            }
        }
        Response::TableColumns(cols) => {
            println!("{:20}\t{}", "Column", "Type");
            println!("{}", "-".repeat(40));
            for (name, ty) in cols {
                println!("{:20}\t{}", name, ty);
            }
        }
        Response::FastReadRow(Some(b64)) => {
            let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64)
                .unwrap_or_default();
            if let Ok(s) = std::str::from_utf8(&bytes) {
                println!("{}", s);
            } else {
                println!("<binary {} bytes>", bytes.len());
            }
        }
        Response::FastReadRow(None) => println!("(no row)"),
        Response::Error { message } => anyhow::bail!("Error: {}", message),
        _ => {}
    }
    Ok(())
}

async fn run_repl(stream: &mut tokio::net::TcpStream) -> Result<()> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let stdin = BufReader::new(tokio::io::stdin());
    let mut lines = stdin.lines();
    loop {
        print!("velo> ");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        if let Some(line) = lines.next_line().await? {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('\\') {
                let cmd = line.split_whitespace().collect::<Vec<_>>();
                match cmd.first().map(|s| *s) {
                    Some("\\q") | Some("\\quit") => break,
                    Some("\\?") | Some("\\h") | Some("\\help") => print_help(),
                    Some("\\dt") => {
                        let resp = send_request(stream, &Request::ListTables).await?;
                        print_response(&resp)?;
                    }
                    Some("\\d") => {
                        let name = cmd.get(1).map(|s| (*s).to_string()).unwrap_or_else(|| "".to_string());
                        if name.is_empty() {
                            eprintln!("\\d <table_name>");
                        } else {
                            let resp = send_request(stream, &Request::DescribeTable { name }).await?;
                            print_response(&resp)?;
                        }
                    }
                    _ => eprintln!("Unknown command. \\? for help."),
                }
                continue;
            }
            if let Err(e) = run_query(stream, line).await {
                eprintln!("{}", e);
            }
        } else {
            break;
        }
    }
    Ok(())
}

fn print_help() {
    println!("  \\dt          list tables");
    println!("  \\d <table>   describe table columns");
    println!("  \\q           quit");
    println!("  \\?           this help");
}
