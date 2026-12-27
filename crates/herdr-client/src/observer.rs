use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

/// What became of a connection, for a log: never what went over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Connecting,
    Connected {
        peer: Option<SocketAddr>,
        took: Duration,
    },
    Failed {
        why: String,
    },
    Stopped {
        after: Duration,
    },
    Quiet,
    Answering,
    Lost {
        why: String,
    },
}

#[derive(Clone, Default)]
pub struct Observer(Option<Arc<dyn Fn(Step) + Send + Sync>>);

impl Observer {
    pub fn new(see: impl Fn(Step) + Send + Sync + 'static) -> Observer {
        Observer(Some(Arc::new(see)))
    }

    pub fn see(&self, step: Step) {
        if let Some(see) = &self.0 {
            see(step);
        }
    }
}

impl fmt::Debug for Observer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Observer({})", self.0.is_some())
    }
}
