//! Export job queue and progress tracking

use crate::library::types::{ExportJob, ExportStatus};
use crate::utils::error::AppResult;
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

/// Export job queue for managing multiple exports
pub struct ExportQueue {
    queue: Arc<Mutex<VecDeque<ExportJob>>>,
    running: Arc<AtomicBool>,
    workers: usize,
}

impl ExportQueue {
    pub fn new(workers: usize) -> Self {
        Self {
            queue: Arc::new(Mutex::new(VecDeque::new())),
            running: Arc::new(AtomicBool::new(true)),
            workers,
        }
    }

    /// Add job to queue
    pub fn enqueue(&self, job: ExportJob) {
        self.queue.lock().unwrap().push_back(job);
    }

    /// Get next job from queue
    pub fn dequeue(&self) -> Option<ExportJob> {
        self.queue.lock().unwrap().pop_front()
    }

    /// Get queue length
    pub fn len(&self) -> usize {
        self.queue.lock().unwrap().len()
    }

    /// Check if queue is empty
    pub fn is_empty(&self) -> bool {
        self.queue.lock().unwrap().is_empty()
    }

    /// Start worker threads
    pub fn start_workers(
        &self,
        process_fn: impl Fn(ExportJob) -> AppResult<()> + Send + Sync + 'static,
    ) {
        let process_fn = Arc::new(process_fn);
        let running = self.running.clone();
        let queue = self.queue.clone();

        for _i in 0..self.workers {
            let process_fn = process_fn.clone();
            let running = running.clone();
            let queue = queue.clone();

            thread::spawn(move || {
                while running.load(Ordering::Relaxed) {
                    let job = queue.lock().unwrap().pop_front();

                    if let Some(mut job) = job {
                        job.status = ExportStatus::Running;
                        let _start_time = std::time::Instant::now();

                        // Process job
                        if let Err(e) = process_fn(job.clone()) {
                            job.status = ExportStatus::Failed;
                            job.error_message = Some(e.to_string());
                        } else {
                            job.status = ExportStatus::Completed;
                        }

                        job.completed_at = Some(chrono::Utc::now());
                        job.progress = 1.0;

                        // In a real implementation, update database here
                    } else {
                        // No jobs, sleep briefly
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }
    }

    /// Stop all workers
    pub fn stop(&self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

/// Export progress reporter
pub struct ProgressReporter {
    #[allow(dead_code)]
    job_id: i64,
    total_steps: u32,
    current_step: u32,
    update_fn: Box<dyn Fn(f32, String) + Send + Sync>,
}

impl ProgressReporter {
    pub fn new(
        job_id: i64,
        total_steps: u32,
        update_fn: impl Fn(f32, String) + Send + Sync + 'static,
    ) -> Self {
        Self {
            job_id,
            total_steps,
            current_step: 0,
            update_fn: Box::new(update_fn),
        }
    }

    /// Report progress for current step
    pub fn step(&mut self, message: &str) {
        self.current_step += 1;
        let progress = self.current_step as f32 / self.total_steps as f32;
        (self.update_fn)(progress, message.to_string());
    }

    /// Report progress with explicit value
    pub fn report(&mut self, progress: f32, message: &str) {
        self.current_step = (progress * self.total_steps as f32) as u32;
        (self.update_fn)(progress, message.to_string());
    }

    /// Complete the job
    pub fn complete(&mut self, message: &str) {
        (self.update_fn)(1.0, message.to_string());
    }
}
