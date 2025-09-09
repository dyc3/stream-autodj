use crate::errors::DjError;
use once_cell::sync::Lazy;
use crate::set;
use proptest::{collection::hash_map, prelude::*};
use regex::Regex;
use std::{
	collections::{HashMap, HashSet, VecDeque},
	fs::File,
	io::{BufReader, Cursor, Read},
};
use rodio::Decoder;
use zip::ZipArchive;
use rand::{Rng, seq::SliceRandom};

static REGEX_IS_LOOP: Lazy<Regex> = Lazy::new(|| Regex::new(r"loop(\d+)?$").unwrap());
static REGEX_IS_DEDICATED_TRANSITION: Lazy<Regex> =
	Lazy::new(|| Regex::new(r"loop(\d+)-to-(\d+)").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongSegment {
	pub id: String,
	pub format: String,
	pub allowed_transitions: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
	pub id: String,
	pub segments: HashMap<String, SongSegment>,
	pub has_end: bool,
	pub has_global_ending: bool,
	pub has_multiple_loops: bool,
	pub has_dedicated_transitions: bool,
	pub is_archive: bool,
}

impl Song {
	/// Reads the song segment from disk for playback.
	pub fn read_segment(
		&self,
		segment: &SongSegment,
		songs_dir: &str,
	) -> Result<Decoder<BufReader<Cursor<Vec<u8>>>>, DjError> {
		let mut data = Vec::new();
		let file_name: String;
		if self.is_archive {
			file_name = format!("{}/{}.zip", songs_dir, self.id);
			let f = File::open(&file_name).unwrap();
			let mut arch = ZipArchive::new(f).unwrap();
			arch.by_name(&format!("{}.{}", segment.id, segment.format))
				.unwrap()
				.read_to_end(&mut data)
				.unwrap();
		} else {
			file_name = format!("{}/{}_{}.{}", songs_dir, self.id, segment.id, segment.format);
			File::open(&file_name).unwrap().read_to_end(&mut data).unwrap();
		};
		Decoder::new(BufReader::new(Cursor::new(data)))
			.map_err(|_| DjError::UnrecognizedSongFormat(file_name))
	}

	/// Makes a randomized plan for playing the song.
	pub fn make_plan<R: Rng + ?Sized>(&self, rng: &mut R) -> Vec<SongSegment> {
		let mut work_queue = VecDeque::new();

		work_queue.push_back((
			vec![self.segments["start"].clone()],
			self.segments[&self.segments["start"].allowed_transitions.clone().into_iter().collect::<Vec<_>>()[0]]
				.clone(),
		));

		while let Some((mut plan, next_seg)) = work_queue.pop_front() {
			assert!(plan.len() <= 100, "plan too long");

			plan.push(next_seg.clone());

			if next_seg.is_end() {
				return plan;
			}

			if plan.len() < 6 || next_seg.is_dedicated_transition() {
				// Randomly pick the next segment.
				let mut transitions = next_seg
					.allowed_transitions
					.clone()
					.into_iter()
					.filter(|s| !self.segments[s].is_end()) // don't end the song too early
					.collect::<Vec<String>>();
				if transitions.is_empty() {
					transitions = next_seg
						.allowed_transitions
						.clone()
						.into_iter()
						.filter(|s| self.segments[s].is_end()) // but, if there aren't any more valid transitions, we need to end the song
						.collect::<Vec<String>>();
				}
				if self.has_global_ending {
					// only add one item to the work queue at a time
					match transitions.choose(rng) {
						Some(next) => {
							work_queue.push_back((plan, self.segments[next].clone()));
						}
						None => {
							return plan;
						}
					}
				} else {
					if !self.has_end && transitions.is_empty() {
						return plan;
					}
					// shuffle is technically not required, but helps to plan more variations in general.
					transitions.shuffle(rng);
					for seg in transitions {
						work_queue.push_back((plan.clone(), self.segments[&seg].clone()));
					}
				}
			} else if self.has_end {
				// The plan is getting too long, but we need a way to end it on an end segment.
				let available_ends = next_seg
					.allowed_transitions
					.clone()
					.into_iter()
					.filter(|s| self.segments[s].is_end())
					.collect::<Vec<String>>();
				// early exit if there is an end segment we can transition to
				if let Some(end_seg) = available_ends.get(0) {
					plan.push(self.segments[end_seg].clone());
					return plan;
				} else {
					// we need to search all possible plans for an end.
					for seg_id in &next_seg.allowed_transitions {
						work_queue.push_back((plan.clone(), self.segments[seg_id].clone()));
					}
				}
			} else {
				return plan;
			}
		}

		panic!("Failed to make plan for song: {}", self.id);
	}
}

impl SongSegment {
	pub fn is_loop(&self) -> bool {
		REGEX_IS_LOOP.is_match(&self.id) && !self.is_dedicated_transition()
	}

	pub fn is_dedicated_transition(&self) -> bool {
		REGEX_IS_DEDICATED_TRANSITION.is_match(&self.id)
	}

	pub fn is_end(&self) -> bool {
		self.id.ends_with("end")
	}
}

#[cfg(test)]
mod test_song_segments {
	use super::*;

	#[test]
	fn test_is_loop() {
		assert!(SongSegment {
			id: "loop".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());

		assert!(SongSegment {
			id: "loop0".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());

		assert!(SongSegment {
			id: "loop1".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());

		assert!(!SongSegment {
			id: "loop0-to-1".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());

		assert!(!SongSegment {
			id: "start".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());

		assert!(!SongSegment {
			id: "end".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_loop());
	}

	#[test]
	fn test_is_dedicated_transition() {
		assert!(!SongSegment {
			id: "loop".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_dedicated_transition());

		assert!(!SongSegment {
			id: "loop0".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_dedicated_transition());

		assert!(SongSegment {
			id: "loop0-to-1".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_dedicated_transition());
	}

	#[test]
	fn test_is_end() {
		assert!(SongSegment {
			id: "end".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_end());

		assert!(SongSegment {
			id: "loop0-end".to_string(),
			format: "wav".to_string(),
			allowed_transitions: set!(),
		}
		.is_end());
	}
}

prop_compose! {
	/// Generates a random valid song segment. May not be valid when put into an actual Song.
	fn song_segment_strategy()
		((id,segment_format) in (r"(start|end|loop(\d(-(to-\d|end)))?)",r"(wav|mp3|ogg|flac)")) -> SongSegment {
		SongSegment {
			id,
			format: segment_format,
			allowed_transitions: set!(),
		}
	}
}

prop_compose! {
	/// Generates a valid Song with kinda random dedicated transitions
	pub fn song_strategy(max_loop_count: u32, has_end: bool)
		(id in "[a-z0-9-]*", loop_count in 1..=max_loop_count, loop_transitions in 0..max_loop_count, has_global_ending: bool) -> Song {
		let mut segment_vec: Vec<SongSegment> = vec![];
		segment_vec.push(SongSegment {
			id: "start".to_string(),
			format:"ogg".to_string(),
			allowed_transitions: set!(),

		});

		match loop_count {
			1 => {
				segment_vec.push(SongSegment {
					id: "loop".to_string(),
					format:"ogg".to_string(),
					allowed_transitions: set!(),
				});
			},
			_ => {
				for i in 0..loop_count {
					segment_vec.push(SongSegment {
						id: format!("loop{}", i),
						format:"ogg".to_string(),
						allowed_transitions: set!(),
					});
				}
			}
		}

		if loop_transitions > 0 {
			let mut transition_count = 0;
			'outer: for from in 0..loop_count {
				for to in 0..loop_count {
					if from == to {
						continue
					}
					segment_vec.push(SongSegment {
						id: format!("loop{}-to-{}", from, to),
						format:"ogg".to_string(),
						allowed_transitions: set!(),
					});
					transition_count += 1;
					if transition_count >= loop_transitions {
						break 'outer;
					}
				}
			}
		}

		if has_end {
			if !has_global_ending && loop_count > 1 {
				for i in 1..=loop_count {
					segment_vec.push(SongSegment {
						id: format!("loop{}-end", i),
						format:"ogg".to_string(),
						allowed_transitions: set!()
					});
				}
			}
			else {
				segment_vec.push(SongSegment {
					id: "end".to_string(),
					format:"ogg".to_string(),
					allowed_transitions: set!()
				});
			}
		}

		let mut segments: HashMap<String, SongSegment> = HashMap::new();
		for seg in segment_vec {
			segments.insert(seg.id.to_string(), seg.clone());
		}
		Song {
			id,
			segments,
			has_end,
			has_global_ending: has_end && (has_global_ending || loop_count == 1),
			has_multiple_loops: loop_count > 1,
			has_dedicated_transitions: loop_transitions > 0,
			is_archive: false,
		}
	}
}

prop_compose! {
	pub fn song_with_transitions_strategy(loop_count: usize, has_end: bool)
		(id in "[a-z0-9-_]*", transitions in hash_map(0..loop_count, 0..loop_count, 1..loop_count).prop_filter("must not transition into same loop".to_owned(), |m| {
			for (from, to) in m {
				if from == to {
					return false;
				}
			}
			true
		})) -> Song {
			let mut segment_vec: Vec<SongSegment> = vec![];
			segment_vec.push(SongSegment {
				id: "start".to_string(),
				format:"ogg".to_string(),
				allowed_transitions: set!(),
			});

			match loop_count {
				1 => {
					segment_vec.push(SongSegment {
						id: "loop".to_string(),
						format:"ogg".to_string(),
						allowed_transitions: set!(),
					});
				},
				_ => {
					for i in 0..loop_count {
						segment_vec.push(SongSegment {
							id: format!("loop{}", i),
							format:"ogg".to_string(),
							allowed_transitions: set!(),
						});
					}
				}
			}

			for (from, to) in transitions {
				if from == to {
					continue;
				}
				segment_vec.push(SongSegment {
					id: format!("loop{}-to-{}", from, to),
					format:"ogg".to_string(),
					allowed_transitions: set!(),
				});
			}

			if has_end {
				segment_vec.push(SongSegment {
					id: "end".to_string(),
					format:"ogg".to_string(),
					allowed_transitions: set!(),
				});
			}

			let mut segments: HashMap<String, SongSegment> = HashMap::new();
			for seg in segment_vec {
				segments.insert(seg.id.to_string(), seg.clone());
			}
			Song {
				id,
				segments,
				has_end,
				has_global_ending: has_end,
				has_multiple_loops: loop_count > 1,
				has_dedicated_transitions: true,
				is_archive: false,
			}
	}
}
