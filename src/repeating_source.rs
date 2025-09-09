use std::time::Duration;

use rodio::{source::Buffered, Source};

/// Internal function that builds a `RepeatCount` object.
pub fn repeat_with_count<I>(input: I, count: u32) -> RepeatCount<I>
where
    I: Source,
    I::Item: Clone,
{
    let input = input.buffered();
    RepeatCount {
        inner: input.clone(),
        next: input,
        count,
        count_remaining: count,
    }
}

/// A source that repeats the given source.
#[derive(Clone)]
pub struct RepeatCount<I>
where
    I: Source,
    I::Item: Clone,
{
    inner: Buffered<I>,
    next: Buffered<I>,
    count: u32,
    count_remaining: u32,
}

impl<I> Iterator for RepeatCount<I>
where
    I: Source,
    I::Item: Clone,
{
    type Item = <I as Iterator>::Item;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(value) = self.inner.next() {
            Some(value)
        } else if self.count_remaining > 1 {
            self.count_remaining -= 1;
            self.inner = self.next.clone();
            self.inner.next()
        } else {
            None
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

impl<I> Source for RepeatCount<I>
where
    I: Source,
    I::Item: Clone,
{
    #[inline]
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    #[inline]
    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    #[inline]
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    #[inline]
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration().map(|d| d * self.count)
    }
}
