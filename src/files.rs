use crate::{
	errors::DjError,
	song::{Song, SongSegment},
};
use once_cell::sync::Lazy;
use regex::Regex;
use std::{
	collections::{HashMap, HashSet},
	fs::File,
	path::Path,
};
use zip::ZipArchive;

static REGEX_IS_LOOP: Lazy<Regex> = Lazy::new(|| Regex::new(r"loop(\d+)?$").unwrap());
static REGEX_IS_DEDICATED_TRANSITION: Lazy<Regex> =
	Lazy::new(|| Regex::new(r"loop(\d+)-to-(\d+)").unwrap());

pub enum FileType {
	SegmentFormat,
	SongArchiveFormat,
}

pub fn detect_file_type(file_name: &str) -> Result<FileType, DjError> {
	let extension = file_name.split('.').last().unwrap();
	match extension {
		"wav" | "ogg" | "mp3" | "flac" => Ok(FileType::SegmentFormat),
		"zip" => Ok(FileType::SongArchiveFormat),
		_ => Err(DjError::UnrecognizedSongFormat(file_name.to_string())),
	}
}

/// Extract the song name from the file name.
///
/// ```
/// ```
/// use stream_autodj::files::get_song_name;
/// assert_eq!(get_song_name("ram_ranch_start.ogg"), Ok("ram_ranch".to_string()));
/// ```
/// ```
pub fn get_song_name(file_name: &str) -> Result<String, DjError> {
	let segments = file_name.split('_').collect::<Vec<_>>();
	let name = segments[..(segments.len()) - 1].join("_");
	if name.is_empty() {
		return Err(DjError::InvalidFileName(file_name.to_string()));
	}
	Ok(name)
}

pub fn parse_segment(file_name: &str) -> Result<SongSegment, DjError> {
	let name_split = file_name.split('_');
	let mut song_segment_split = name_split.last().unwrap().split('.');
	let song_segment_id = song_segment_split
		.next()
		.ok_or_else(|| DjError::InvalidFileName(file_name.to_string()))?;
	let song_segment_format = song_segment_split
		.next()
		.ok_or_else(|| DjError::UnrecognizedSongFormat(file_name.to_string()))?;
	let segment = SongSegment {
		id: song_segment_id.to_string(),
		format: song_segment_format.to_string(),
		allowed_transitions: HashSet::new(),
	};

	Ok(segment)
}

pub fn initialize_songs<P: AsRef<Path>>(paths: &[P]) -> Result<HashMap<String, Song>, DjError> {
	let mut songs = HashMap::new();
	for path in paths {
		let path = path.as_ref();
		let file_name = match path.file_name().unwrap().to_str() {
			Some(val) => val,
			None => {
				println!("Warning: Path contains non-Unicode characters. Dropping.");
				continue;
			}
		};
		let file_type = match detect_file_type(file_name) {
			Ok(val) => val,
			Err(e) => {
				println!("Warning: {}. Dropping.", e);
				continue;
			}
		};

		match file_type {
			FileType::SegmentFormat => {
				let song_id = get_song_name(file_name)?;
				let segment = parse_segment(file_name)?;
				let song = songs.entry(song_id.to_string()).or_insert(Song {
					id: song_id,
					segments: HashMap::new(),
					has_end: false,
					has_global_ending: false,
					has_multiple_loops: false,
					has_dedicated_transitions: false,
					is_archive: false,
				});
				if !song.has_end && segment.id.ends_with("end") {
					song.has_end = true;
					song.has_global_ending = segment.id == "end";
				}
				if segment.id != "loop" && REGEX_IS_LOOP.is_match(&segment.id) {
					song.has_multiple_loops = true;
				}
				if REGEX_IS_DEDICATED_TRANSITION.is_match(&segment.id) {
					song.has_dedicated_transitions = true;
				}
				if song.segments.contains_key(&segment.id) {
					// Having multiple files with the same ID is ambiguous.
					return Err(DjError::MultipleSegmentsWithSameId(
						song.id.to_string(),
						segment.id,
					));
				}
				song.segments.entry(segment.id.to_string()).or_insert(segment);
			}
			FileType::SongArchiveFormat => {
				let archive = ZipArchive::new(File::open(path).unwrap()).unwrap();
				let song_id = file_name
					.split('.')
					.next()
					.ok_or_else(|| DjError::InvalidFileName(file_name.to_string()))?
					.to_string();
				println!("Encountered Archive {}.", song_id);
				let song = songs.entry(song_id.to_string()).or_insert(Song {
					id: song_id,
					segments: HashMap::new(),
					has_end: false,
					has_global_ending: false,
					has_multiple_loops: false,
					has_dedicated_transitions: false,
					is_archive: true,
				});
				for segment_path in archive.file_names() {
					let segment = parse_segment(segment_path)?;
					if !song.has_end && segment.id.ends_with("end") {
						song.has_end = true;
						song.has_global_ending = segment.id == "end";
					}
					if segment.id != "loop" && REGEX_IS_LOOP.is_match(&segment.id) {
						song.has_multiple_loops = true;
					}
					if REGEX_IS_DEDICATED_TRANSITION.is_match(&segment.id) {
						song.has_dedicated_transitions = true;
					}
					if song.segments.contains_key(&segment.id) {
						// Having multiple files with the same ID is ambiguous.
						return Err(DjError::MultipleSegmentsWithSameId(
							song.id.to_string(),
							segment.id,
						));
					}
					song.segments.entry(segment.id.to_string()).or_insert(segment);
				}
			}
		}
	}

	Ok(songs)
}

pub fn initialize_transitions(songs: &mut HashMap<String, Song>) {
	for song in songs.values_mut() {
		let clone_segments = &song.segments.clone();

		for song_segment in song.segments.values_mut() {
			if song_segment.is_dedicated_transition() {
				let loop_nums = REGEX_IS_DEDICATED_TRANSITION
					.captures(&song_segment.id)
					.unwrap();
				let loop_to = loop_nums.get(2).unwrap();
				song_segment
					.allowed_transitions
					.insert(format!("loop{}", loop_to.as_str()));
			} else if song.has_multiple_loops && song_segment.is_loop() {
				if song.has_end && song.has_global_ending {
					song_segment.allowed_transitions.insert("end".to_string());
				}

				for seg in clone_segments.values() {
					if song.has_dedicated_transitions
						&& song_segment.is_loop()
						&& seg.is_dedicated_transition()
					{
						if seg.id.starts_with(&format!("{}-to", &song_segment.id)) {
							song_segment.allowed_transitions.insert(seg.id.clone());
						}
					} else if !song.has_global_ending
						&& seg.id == format!("{}-end", &song_segment.id)
					{
						song_segment.allowed_transitions.insert(seg.id.clone());
					} else if !song.has_dedicated_transitions
						&& song.has_multiple_loops
						&& song_segment.is_loop()
						&& seg.is_loop()
					{
						if seg.id == song_segment.id {
							continue;
						}
						song_segment.allowed_transitions.insert(seg.id.clone());
					}
				}
			} else {
				match song_segment.id.as_str() {
					"start" => {
						song_segment.allowed_transitions.insert(if song.has_multiple_loops {
							"loop0".to_string()
						} else {
							"loop".to_string()
						});
					}
					"loop" => {
						if song.has_end && song.has_global_ending {
							song_segment.allowed_transitions.insert("end".to_string());
						}
					}
					_ => {}
				}
			}
		}
	}
}

#[cfg(test)]
mod test_song_parsing {
	use super::*;
	use crate::{map, set};
	use std::fs;

	#[test]
	fn test_song_archive() {
		let paths = fs::read_dir("test-data/test_song_archive")
			.expect("Unable to list files in songs-dir.");
		let path_strings = paths
			.map(|p| p.unwrap().path().display().to_string())
			.collect::<Vec<_>>();
		let songs = initialize_songs(&path_strings).unwrap();
		assert_eq!(
			songs["song_archive"],
			Song {
				id: "song_archive".to_string(),
				segments: map!(
				"start".to_string() => SongSegment {
					id: "start".to_string(),
					format:"wav".to_string(),
					allowed_transitions: HashSet::new(),

				},
				"loop".to_string() => SongSegment {
					id: "loop".to_string(),
					format:"wav".to_string(),
					allowed_transitions: HashSet::new(),

				}),
				has_end: false,
				has_global_ending: false,
				has_multiple_loops: false,
				has_dedicated_transitions: false,
				is_archive: true,
			}
		)
	}

	#[test]
	fn test_initialize_songs() {
		let paths = [
			"songs/song_1_start.ogg",
			"songs/song_1_loop.ogg",
			"songs/song_1_end.ogg",
			"songs/song_2_start.ogg",
			"songs/song_2_loop0.ogg",
			"songs/song_2_loop1.ogg",
			"songs/song_2_end.ogg",
			"songs/y3_start.ogg",
			"songs/y3_loop0.ogg",
			"songs/y3_loop0-to-1.ogg",
			"songs/y3_loop1.ogg",
			"songs/y3_end.ogg",
			"songs/song_wav_start.wav",
			"songs/song_wav_loop.wav",
			"songs/song_wav_end.wav",
		];
		let songs = initialize_songs(&paths).unwrap();
		assert_eq!(
			songs["song_1"],
			Song {
				id: "song_1".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop".to_string() => SongSegment {
						id: "loop".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: false,
				has_dedicated_transitions: false,
				is_archive: false,
			}
		);
		assert_eq!(
			songs["song_2"],
			Song {
				id: "song_2".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0".to_string() => SongSegment {
						id: "loop0".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop1".to_string() => SongSegment {
						id: "loop1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: true,
				has_dedicated_transitions: false,
				is_archive: false,
			}
		);
		assert_eq!(
			songs["y3"],
			Song {
				id: "y3".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0".to_string() => SongSegment {
						id: "loop0".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0-to-1".to_string() => SongSegment {
						id: "loop0-to-1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop1".to_string() => SongSegment {
						id: "loop1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: true,
				has_dedicated_transitions: true,
				is_archive: false,
			}
		);
		assert_eq!(
			songs["song_wav"],
			Song {
				id: "song_wav".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"wav".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop".to_string() => SongSegment {
						id: "loop".to_string(),
						format:"wav".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"wav".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: false,
				has_dedicated_transitions: false,
				is_archive: false,
			}
		);
	}

	#[test]
	#[should_panic(
		expected = "called `Result::unwrap()` on an `Err` value: MultipleSegmentsWithSameId(\"song_format\", \"loop\")"
	)]
	fn test_detect_duplicate_segment() {
		let paths = [
			"song_format_start.wav",
			"song_format_end.wav",
			"song_format_loop.wav",
			"song_format_loop.ogg",
		];
		initialize_songs(&paths).unwrap();
	}

	#[test]
	fn test_initialize_transitions() {
		let mut songs = map! {
			"1".to_string() => Song {
				id: "1".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop".to_string() => SongSegment {
						id: "loop".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: false,
				has_dedicated_transitions: false,
				is_archive: false,
			},
			"2".to_string() => Song {
				id: "2".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0".to_string() => SongSegment {
						id: "loop0".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop1".to_string() => SongSegment {
						id: "loop1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: true,
				has_dedicated_transitions: false,
				is_archive: false,
			},
			"3".to_string() => Song {
				id: "3".to_string(),
				segments: map!(
					"start".to_string() => SongSegment {
						id: "start".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0".to_string() => SongSegment {
						id: "loop0".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop0-to-1".to_string() => SongSegment {
						id: "loop0-to-1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"loop1".to_string() => SongSegment {
						id: "loop1".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					},
					"end".to_string() => SongSegment {
						id: "end".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: HashSet::new(),
					}
				),
				has_end: true,
				has_global_ending: true,
				has_multiple_loops: true,
				has_dedicated_transitions: true,
				is_archive: false,
			}
		};

		initialize_transitions(&mut songs);

		assert_eq!(
			songs["1"].segments["start"].allowed_transitions,
			set!["loop".to_string()]
		);
		assert_eq!(
			songs["1"].segments["loop"].allowed_transitions,
			set!["end".to_string()]
		);
		assert_eq!(songs["1"].segments["end"].allowed_transitions, HashSet::new());

		assert_eq!(
			songs["2"].segments["start"].allowed_transitions,
			set!["loop0".to_string()]
		);
		assert_eq!(
			songs["2"].segments["loop0"].allowed_transitions,
			set!["loop1".to_string(), "end".to_string()]
		);
		assert_eq!(
			songs["2"].segments["loop1"].allowed_transitions,
			set!["loop0".to_string(), "end".to_string()]
		);
		assert_eq!(songs["2"].segments["end"].allowed_transitions, HashSet::new());

		assert_eq!(
			songs["3"].segments["start"].allowed_transitions,
			set!["loop0".to_string()]
		);
		assert_eq!(
			songs["3"].segments["loop0"].allowed_transitions,
			set!["loop0-to-1".to_string(), "end".to_string()]
		);
		assert_eq!(
			songs["3"].segments["loop0-to-1"].allowed_transitions,
			set!["loop1".to_string()]
		);
		assert_eq!(
			songs["3"].segments["loop1"].allowed_transitions,
			set!["end".to_string()]
		);
		assert_eq!(songs["3"].segments["end"].allowed_transitions, HashSet::new());
	}
}
