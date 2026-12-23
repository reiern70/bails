//! `cargo bails admin`: writes an admin application on Bails for a database (#864), or checks the database
//! against the schema of one written (`--check`), or updates one written after a migration (`--update`).

use std::process::ExitCode;

use bails_crudifier::cli::{self, Command, USAGE};
use bails_crudifier::migrations::{FOLDER, MARK};

fn main() -> ExitCode {
    let command = match cli::parse(std::env::args().skip(1), std::env::var("DATABASE_URL").ok()) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let Command::Admin(admin) = command else {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    };
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if admin.check {
        return match runtime.block_on(cli::check(&admin)) {
            Ok(drift) if drift.is_empty() => {
                println!("The database is as {} was written from it.", admin.out.display());
                ExitCode::SUCCESS
            }
            Ok(drift) => {
                for change in &drift {
                    eprintln!("drift: {change}");
                }
                eprintln!("error: the database changed since {} was written", admin.out.display());
                ExitCode::FAILURE
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if admin.update {
        return match runtime.block_on(cli::update(&admin)) {
            Ok((updated, notes)) => {
                for note in &notes {
                    eprintln!("note: {note}");
                }
                for (what, paths) in [
                    ("added", &updated.added),
                    ("replaced", &updated.replaced),
                    ("merged", &updated.merged),
                    ("removed", &updated.removed),
                ] {
                    for path in paths {
                        println!("{what}: {path}");
                    }
                }
                for kept in &updated.kept {
                    println!("kept: {kept}");
                }
                for path in &updated.conflicts {
                    eprintln!("conflict: {path}");
                }
                if updated.conflicts.is_empty() {
                    println!("Updated {}.", admin.out.display());
                    ExitCode::SUCCESS
                } else {
                    eprintln!("error: resolve the conflicts marked in {}", admin.out.display());
                    ExitCode::FAILURE
                }
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    match runtime.block_on(cli::run(&admin)) {
        Ok(written) => {
            for note in &written.notes {
                eprintln!("note: {note}");
            }
            println!("Wrote {} files into {}.", written.files, admin.out.display());
            if admin.with_migrations {
                println!(
                    "Record the baseline as applied: run {} on the database, as psql -f, or the mysql or sqlite3 client, does",
                    admin.out.join(FOLDER).join(MARK).display()
                );
            }
            if admin.options.mcp {
                println!("The MCP server is at /mcp: BAILS_ADMIN_MCP_TOKENS=role:token names who it answers.");
            }
            println!("Run it: cd {} && DATABASE_URL=... cargo run", admin.out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
