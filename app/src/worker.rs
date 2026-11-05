//! Playback calls off the UI thread: starting a song opens its file and the
//! sound device, which can take a while (a sleeping network drive, exclusive
//! mode), so one worker thread runs them in the order they were asked for.
//! The window follows through the backend's player events.

use std::sync::mpsc::{Sender, channel};

type Job<T> = Box<dyn FnOnce(&T) + Send>;

/// Runs jobs on its own thread, one at a time, in order.
pub struct Worker<T> {
    tx: Sender<Job<T>>,
}

impl<T: Send + 'static> Worker<T> {
    /// A worker that hands each job `target`.
    pub fn new(target: T) -> Worker<T> {
        let (tx, rx) = channel::<Job<T>>();
        std::thread::Builder::new()
            .name("playback".into())
            .spawn(move || {
                for job in rx {
                    job(&target);
                }
            })
            .expect("a thread can be started");
        Worker { tx }
    }

    /// Run `job` on the worker's thread after the ones asked for before it.
    pub fn run(&self, job: impl FnOnce(&T) + Send + 'static) {
        let _ = self.tx.send(Box::new(job));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn jobs_run_in_order_off_the_calling_thread() {
        let worker = Worker::new(String::from("engine"));
        let (tx, rx) = channel();
        for i in 0..3 {
            let tx = tx.clone();
            worker.run(move |target: &String| {
                let _ = tx.send((i, target.clone(), std::thread::current().id()));
            });
        }
        let done: Vec<_> = (0..3).map(|_| rx.recv_timeout(Duration::from_secs(2)).expect("a job ran")).collect();
        assert_eq!(done.iter().map(|d| d.0).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(done.iter().all(|d| d.1 == "engine" && d.2 != std::thread::current().id()));
    }
}
