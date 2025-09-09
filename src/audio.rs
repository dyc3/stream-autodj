use crate::{
	args::Args,
	files::{initialize_songs, initialize_transitions},
	repeating_source,
};
use rand::{seq::SliceRandom, Rng};
use rodio::{Sink, Source};
use std::{error::Error, fs, time::Duration};

pub fn run(args: Args) -> Result<(), Box<dyn Error>> {
	let songs_dir = &args.songs_dir;
	let paths = fs::read_dir(songs_dir)?;
	let path_strings = paths
		.map(|p| p.unwrap().path().display().to_string())
		.collect::<Vec<_>>();

	let mut songs = initialize_songs(&path_strings)?;
	initialize_transitions(&mut songs);
	println!("Found {} songs.", songs.len());

	let mut rng = rand::thread_rng();
	let stream_handle = rodio::OutputStreamBuilder::open_default_stream()?;
	let mixer = stream_handle.mixer();
	let sink = Sink::connect_new(&mixer);

	loop {
		let current_song_id = args
			.override_song
			.as_deref()
			.unwrap_or_else(|| songs.keys().collect::<Vec<_>>().choose(&mut rng).unwrap());
		println!("Now playing: {}.", current_song_id);
		let current_song = &songs[current_song_id];

		let plan = current_song.make_plan(&mut rng);
		println!(
			"Plan: {:?}.",
			plan.clone().iter().map(|x| x.id.clone()).collect::<Vec<_>>()
		);

		for segment in &plan {
			let source = current_song.read_segment(segment, songs_dir)?;
			if args.debug_wait_each_segment {
				println!("Playing segment: {}.", segment.id);
			}
			if segment.is_loop() && !segment.is_dedicated_transition() {
				let repeat_counts: u32 = rng.gen_range(5..args.max_repeats);
				println!("Repeating {} {} times.", segment.id, repeat_counts);
				sink.append(repeating_source::repeat_with_count(source, repeat_counts));
			} else {
				sink.append(source);
			}
			if args.debug_wait_each_segment {
				sink.sleep_until_end();
			}
		}
		if !current_song.has_end {
			let segment = plan.last().unwrap();
			let source_end = current_song.read_segment(segment, songs_dir)?;
			sink.append(source_end.fade_in(Duration::from_millis(8000)));
		}

		sink.sleep_until_end();
	}
}

#[cfg(test)]
mod test_song_planning {
	use crate::{
		files::{initialize_songs, initialize_transitions},
		map,
		song::{song_strategy, song_with_transitions_strategy, Song},
	};
	use proptest::prelude::*;
	use rand;
	use std::collections::HashMap;

	/// Specifically test for a song that is intentionally really complicated. This is
	/// intended to test performance and benchmark the speed of the planning algorithm.
	///
	/// The hypothetical song `big` has 2 groups of loops that can transition to each other
	/// in a circle, and can only transition in one direction between these groups.
	/// It also only has dedicated transitions and has only 1 loop specific ending.
	///
	/// `big_no_trans` has no dedicated transitions, but only has dedicated ends.
	///
	/// TODO: when benchmark tests become stable, switch this test to that. https://doc.rust-lang.org/1.5.0/book/benchmark-tests.html
	#[test]
	fn bench_big_song_plan() {
		let paths = [
			"songs/big_start.ogg",
			"songs/big_loop0.ogg",
			"songs/big_loop0-to-1.ogg",
			"songs/big_loop1.ogg",
			"songs/big_loop1-to-0.ogg",
			"songs/big_loop1-to-2.ogg",
			"songs/big_loop1-to-3.ogg",
			"songs/big_loop1-to-5.ogg",
			"songs/big_loop2.ogg",
			"songs/big_loop2-to-3.ogg",
			"songs/big_loop3.ogg",
			"songs/big_loop3-to-0.ogg",
			"songs/big_loop3-to-1.ogg",
			"songs/big_loop3-to-4.ogg",
			"songs/big_loop4.ogg",
			"songs/big_loop4-to-5.ogg",
			"songs/big_loop5.ogg",
			"songs/big_loop5-to-0.ogg",
			"songs/big_loop5-to-6.ogg",
			"songs/big_loop6.ogg",
			"songs/big_loop6-to-7.ogg",
			"songs/big_loop6-to-9.ogg",
			"songs/big_loop7.ogg",
			"songs/big_loop7-to-8.ogg",
			"songs/big_loop8.ogg",
			"songs/big_loop8-to-9.ogg",
			"songs/big_loop9.ogg",
			"songs/big_loop9-to-10.ogg",
			"songs/big_loop10.ogg",
			"songs/big_loop10-to-6.ogg",
			"songs/big_loop10-to-7.ogg",
			"songs/big_loop10-end.ogg",
			"songs/big_no_trans_start.ogg",
			"songs/big_no_trans_loop0.ogg",
			"songs/big_no_trans_loop1.ogg",
			"songs/big_no_trans_loop2.ogg",
			"songs/big_no_trans_loop3.ogg",
			"songs/big_no_trans_loop4.ogg",
			"songs/big_no_trans_loop5.ogg",
			"songs/big_no_trans_loop6.ogg",
			"songs/big_no_trans_loop7.ogg",
			"songs/big_no_trans_loop8.ogg",
			"songs/big_no_trans_loop9.ogg",
			"songs/big_no_trans_loop10.ogg",
			"songs/big_no_trans_loop11.ogg",
			"songs/big_no_trans_loop12.ogg",
			"songs/big_no_trans_loop13.ogg",
			"songs/big_no_trans_loop14.ogg",
			"songs/big_no_trans_loop15.ogg",
			"songs/big_no_trans_loop16.ogg",
			"songs/big_no_trans_loop17.ogg",
			"songs/big_no_trans_loop18.ogg",
			"songs/big_no_trans_.ogg",
			"songs/big_no_trans_loop20.ogg",
			"songs/big_no_trans_loop20-end.ogg",
		];
		let mut rng = rand::thread_rng();
		let mut songs = initialize_songs(&paths).unwrap();
		initialize_transitions(&mut songs);
		let big_ass_song = songs["big"].clone();
		assert_eq!(big_ass_song.has_end, true);
		assert_eq!(big_ass_song.has_global_ending, false);
		assert_eq!(big_ass_song.has_multiple_loops, true);
		assert_eq!(big_ass_song.has_dedicated_transitions, true);
		let plan = big_ass_song.make_plan(&mut rng);
		assert!(plan.len() >= 3);
		assert_eq!(&plan.first().unwrap().id, &"start".to_string());
		assert!(&plan.last().unwrap().id.ends_with("end"));
		println!("{:?}", plan.iter().map(|x| x.id.clone()).collect::<Vec<_>>());

		let big_ass_song = songs["big_no_trans"].clone();
		let plan = big_ass_song.make_plan(&mut rng);
		assert!(plan.len() >= 3);
		assert_eq!(&plan.first().unwrap().id, &"start".to_string());
		assert!(&plan.last().unwrap().id.ends_with("end"));
		println!("{:?}", plan.iter().map(|x| x.id.clone()).collect::<Vec<_>>());
	}

	proptest! {
		#[test]
		fn prop_plan_should_end_with_end(song in song_strategy(12, true)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert!(&plan.last().unwrap().id.ends_with("end"));
		}

		#[test]
		fn prop_plan_should_not_end_with_end(song in song_strategy(12, false)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert_ne!(&plan.last().unwrap().id, &"end".to_string())
		}

		#[test]
		fn prop_plan_should_always_start_with_start(song in song_strategy(12, true)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert_eq!(&plan.first().unwrap().id, &"start".to_string())
		}

		#[test]
		fn prop_plan_should_always_be_at_least_3(song in song_strategy(12, true)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert!(plan.len() >= 3)
		}

		#[test]
		fn prop_plan_should_always_be_at_least_2(song in song_strategy(12, false)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert!(plan.len() >= 2);
		}

		#[test]
		fn prop_plan_should_never_end_with_transition(song in song_with_transitions_strategy(12, false)) {
			let mut rng = rand::thread_rng();
			let song_id = song.id.to_string();
			let mut songs: HashMap<String, Song> = map!(song_id.clone() => song);
			initialize_transitions(&mut songs);
			let plan = songs[&song_id].make_plan(&mut rng);
			prop_assert!(!plan.last().unwrap().is_dedicated_transition())
		}
	}
}
