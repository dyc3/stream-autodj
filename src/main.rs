use clap::Parser;
use stream_autodj::{args::Args, audio::run};

fn main() {
	let args = Args::parse();

	if let Err(e) = run(args) {
		eprintln!("Error: {}.", e);
		std::process::exit(1);
	}
}
