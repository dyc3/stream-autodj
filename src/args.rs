use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub struct Args {
    /// Overrides song selection with this song.
    pub override_song: Option<String>,

    /// Sets a custom config file
    #[arg(short, long, default_value = "./songs")]
    pub songs_dir: String,

    /// Sets the max number of loop repeats
    #[arg(long, default_value_t = 13)]
    pub max_repeats: u32,

    /// Force the program to wait for the sink to empty after each source is added to the sink
    #[arg(long)]
    pub debug_wait_each_segment: bool,
}
