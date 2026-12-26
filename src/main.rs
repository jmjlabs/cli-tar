use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use cli_tar::{create_archive, extract_archive, list_archive};

#[derive(Parser, Debug)]
#[command(
    name = "cli-tar",
    version,
    about = "POSIX USTAR tape archive creator, lister, and extractor"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Create a new .tar archive from files or directories
    Create {
        /// Output archive path ('-' for stdout)
        #[arg(short = 'f', long = "file", default_value = "-")]
        file: String,
        /// Input paths to archive
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
    },
    /// List contents of a .tar archive
    List {
        /// Archive path ('-' for stdin)
        #[arg(short = 'f', long = "file", default_value = "-")]
        file: String,
    },
    /// Extract contents of a .tar archive
    Extract {
        /// Archive path ('-' for stdin)
        #[arg(short = 'f', long = "file", default_value = "-")]
        file: String,
        /// Destination directory
        #[arg(short = 'C', long = "directory", default_value = ".")]
        directory: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("cli-tar: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> io::Result<()> {
    match cli.command {
        Commands::Create { file, inputs } => {
            if file == "-" {
                let stdout = io::stdout();
                let mut w = BufWriter::new(stdout.lock());
                create_archive(&mut w, &inputs)?;
                w.flush()
            } else {
                let mut w = BufWriter::new(File::create(&file)?);
                create_archive(&mut w, &inputs)?;
                w.flush()
            }
        }
        Commands::List { file } => {
            let headers = if file == "-" {
                let stdin = io::stdin();
                list_archive(stdin.lock())?
            } else {
                list_archive(BufReader::new(File::open(&file)?))?
            };
            for h in headers {
                println!("{:>10}  {}", h.size, h.name);
            }
            Ok(())
        }
        Commands::Extract { file, directory } => {
            if file == "-" {
                let stdin = io::stdin();
                extract_archive(stdin.lock(), &directory)?;
            } else {
                extract_archive(BufReader::new(File::open(&file)?), &directory)?;
            }
            Ok(())
        }
    }
}
