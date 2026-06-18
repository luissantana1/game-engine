use std::any::{Any, TypeId};
use std::collections::HashMap;

pub trait Event: Any + Send + Sync {
    fn event_name(&self) -> &'static str;
}

pub trait EventListener<E: Event>: Send + Sync {
    fn on_event(&mut self, event: &E);
}

type BoxedCallback = Box<dyn FnMut(&dyn Any) + Send>;

pub struct EventSystem {
    listeners: HashMap<TypeId, Vec<BoxedCallback>>,
}

impl EventSystem {
    pub fn new() -> Self {
        Self {
            listeners: HashMap::new(),
        }
    }

    pub fn subscribe<E: Event + 'static, F>(&mut self, mut callback: F)
    where
        F: FnMut(&E) + Send + 'static,
    {
        let type_id = TypeId::of::<E>();
        let boxed: BoxedCallback = Box::new(move |any| {
            if let Some(event) = any.downcast_ref::<E>() {
                callback(event);
            }
        });
        self.listeners.entry(type_id).or_default().push(boxed);
    }

    pub fn subscribe_listener<E: Event + 'static>(&mut self, listener: Box<dyn EventListener<E>>) {
        let type_id = TypeId::of::<E>();
        let mut listener = listener;
        let boxed: BoxedCallback = Box::new(move |any| {
            if let Some(event) = any.downcast_ref::<E>() {
                listener.on_event(event);
            }
        });
        self.listeners.entry(type_id).or_default().push(boxed);
    }

    pub fn dispatch<E: Event + 'static>(&mut self, event: &E) {
        let type_id = TypeId::of::<E>();
        if let Some(callbacks) = self.listeners.get_mut(&type_id) {
            for cb in callbacks.iter_mut() {
                cb(event);
            }
        }
    }

    pub fn clear(&mut self) {
        self.listeners.clear();
    }

    pub fn listener_count(&self) -> usize {
        self.listeners.values().map(|v| v.len()).sum()
    }
}

impl Default for EventSystem {
    fn default() -> Self {
        Self::new()
    }
}
