//! Same solver in a blocking native call and a browser-driven poll loop.
//! One outstanding batch at a time, reduced in partition order.
use super::{Card, Model, evaluate};
use std::{
    cell::RefCell,
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};
type Output = Result<(Vec<u8>, Card), String>;

#[derive(Default)]
struct Exchange {
    request: Vec<f64>,
    reply: Option<Vec<f64>>,
}
pub(super) struct Pool {
    pub width: usize,
    exchange: Option<Rc<RefCell<Exchange>>>,
}
impl Pool {
    pub(super) fn native(width: usize) -> Self {
        Self {
            width,
            exchange: None,
        }
    }
    pub async fn run(&self, job: Vec<f64>) -> Result<Vec<f64>, String> {
        if let Some(exchange) = &self.exchange {
            exchange.borrow_mut().request = job;
            return poll_fn(|_| match exchange.borrow_mut().reply.take() {
                Some(data) => Poll::Ready(Ok(data)),
                None => Poll::Pending,
            })
            .await;
        }
        std::thread::scope(|scope| {
            let width = self.width;
            let job = &job;
            let jobs: Vec<_> = (0..self.width)
                .map(|id| scope.spawn(move || evaluate(job, id, width)))
                .collect();
            let mut values = Vec::new();
            for handle in jobs {
                values.extend(handle.join().map_err(|_| "fit worker failed")??)
            }
            Ok(values)
        })
    }
}

impl Model {
    pub fn convert(&self, input: &[u8]) -> Output {
        let width = if self.stops.len() < 512 || cfg!(target_arch = "wasm32") {
            1
        } else {
            std::thread::available_parallelism()
                .map_or(1, usize::from)
                .min(6)
        };
        let pool = Pool::native(width);
        match Box::pin(self.fit(input, &pool))
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(v) => v,
            Poll::Pending => Err("unexpected asynchronous fit".into()),
        }
    }
}

/// A conversion in progress, owned by one JS adapter. Poll only after
/// returning every partition of the preceding batch.
pub struct Conversion {
    exchange: Rc<RefCell<Exchange>>,
    future: Pin<Box<dyn Future<Output = Output>>>,
    done: bool,
}
impl Conversion {
    pub fn new(model: Model, data: Vec<u8>, workers: usize) -> Self {
        let exchange = Rc::new(RefCell::new(Exchange::default()));
        let width = if model.stops.len() < 512 {
            1
        } else {
            workers.clamp(1, 8)
        };
        let pool = Pool {
            width,
            exchange: Some(exchange.clone()),
        };
        let future = Box::pin(async move { model.fit(&data, &pool).await });
        Self {
            future,
            exchange,
            done: false,
        }
    }
    pub fn advance(&mut self, reply: Vec<f64>) -> Result<Option<(Vec<u8>, Card)>, String> {
        if self.done {
            return Err("conversion already complete".into());
        }
        if !reply.is_empty() {
            self.exchange.borrow_mut().reply = Some(reply)
        }
        match self
            .future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(v) => {
                self.done = true;
                v.map(Some)
            }
            Poll::Pending => Ok(None),
        }
    }
    pub fn take_request(&self) -> Vec<f64> {
        std::mem::take(&mut self.exchange.borrow_mut().request)
    }
}
