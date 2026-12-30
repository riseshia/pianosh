//! Work on several cores, together no more than allowed, however deep one part of the work starts others.

/// How many more threads may work beside those that do.
struct Free(std::sync::Mutex<usize>);

static FREE: std::sync::LazyLock<Free> = std::sync::LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    // The computer is also used for other things.
    Free::beside_one(cores.div_ceil(2))
});

/// Half of them are used unless this is called before any work has begun.
pub fn use_cores(count: usize) {
    *FREE.0.lock().unwrap() = count.max(1) - 1;
}

/// The results in their order. This thread works too, and others join it whenever a core is free.
pub fn at_once<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    FREE.at_once(count, work)
}

struct Place<'a>(&'a Free);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() += 1;
    }
}

impl Free {
    fn beside_one(cores: usize) -> Self {
        Free(std::sync::Mutex::new(cores - 1))
    }

    fn place(&self) -> Option<Place<'_>> {
        let mut free = self.0.lock().unwrap();
        *free = free.checked_sub(1)?;
        Some(Place(self))
    }

    fn at_once<T: Send>(&self, count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let take = || Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).filter(|i| *i < count);
        let (take, work) = (&take, &work);
        let mut done = std::thread::scope(|scope| {
            let (mut done, mut helpers) = (vec![], vec![]);
            while let Some(i) = take() {
                if i + 1 < count
                    && let Some(place) = self.place()
                {
                    helpers.push(scope.spawn(move || {
                        let _place = place;
                        let own = std::iter::from_fn(|| take().map(|i| (i, work(i))));
                        own.collect::<Vec<_>>()
                    }));
                }
                done.push((i, work(i)));
            }
            for helper in helpers {
                let found = helper.join();
                done.extend(found.unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
            }
            done
        });
        done.sort_unstable_by_key(|(i, _)| *i);
        done.into_iter().map(|(_, result)| result).collect()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn work_within_work_keeps_to_the_cores() {
        const CORES: usize = 3;
        let free = super::Free::beside_one(CORES);
        let (now, most) = (
            std::sync::atomic::AtomicUsize::new(0),
            std::sync::atomic::AtomicUsize::new(0),
        );
        let order = std::sync::atomic::Ordering::SeqCst;
        let results = free.at_once(8, |i| {
            free.at_once(5, |j| {
                most.fetch_max(now.fetch_add(1, order) + 1, order);
                std::thread::sleep(std::time::Duration::from_millis(2));
                now.fetch_sub(1, order);
                10 * i + j
            })
        });
        let all: Vec<_> = (0..8).flat_map(|i| (0..5).map(move |j| 10 * i + j)).collect();
        assert_eq!(results.concat(), all);
        assert_eq!(most.into_inner(), CORES);
        assert_eq!(free.0.into_inner().unwrap(), CORES - 1);
    }
}
