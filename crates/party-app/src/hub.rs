use std::collections::HashMap;
use std::sync::Mutex;

use party_core::{CoreError, Mutation, Platform};
use party_types::{PlayerView, PublicView};
use tokio::sync::watch;

#[derive(Default)]
struct Streams {
    screens: HashMap<String, watch::Sender<Option<PublicView>>>,
    players: HashMap<String, watch::Sender<Option<PlayerView>>>,
}

pub struct Hub {
    streams: Mutex<Streams>,
    presence: Mutex<HashMap<String, usize>>,
}

impl Hub {
    pub fn new() -> Self {
        Self {
            streams: Mutex::new(Streams::default()),
            presence: Mutex::new(HashMap::new()),
        }
    }

    pub fn publish(&self, mutation: &Mutation) {
        let streams = self.streams.lock().expect("hub");
        if let Some(tx) = streams.screens.get(&mutation.public.room_code) {
            publish_latest(tx, &mutation.public, |v| v.revision);
        }
        for (token, view) in &mutation.player_views {
            if let Some(tx) = streams.players.get(token) {
                publish_latest(tx, view, |v| v.public.revision);
            }
        }
    }

    pub fn subscribe_screen(&self, room_code: String) -> watch::Receiver<Option<PublicView>> {
        let mut streams = self.streams.lock().expect("hub");
        streams
            .screens
            .entry(room_code)
            .or_insert_with(|| watch::channel(None).0)
            .subscribe()
    }

    pub fn release_screen(&self, room_code: &str) {
        let mut streams = self.streams.lock().expect("hub");
        if streams
            .screens
            .get(room_code)
            .is_some_and(|tx| tx.receiver_count() == 0)
        {
            streams.screens.remove(room_code);
        }
    }

    fn subscribe_player(&self, token: String) -> watch::Receiver<Option<PlayerView>> {
        let mut streams = self.streams.lock().expect("hub");
        streams
            .players
            .entry(token)
            .or_insert_with(|| watch::channel(None).0)
            .subscribe()
    }

    /// A token can have more than one socket (multiple tabs, reloads).
    /// Serialize presence changes, so an old socket's close cannot mark a
    /// newly opened socket as disconnected.
    pub fn connect_player(
        &self,
        platform: &Platform,
        token: &str,
    ) -> Result<(PlayerView, watch::Receiver<Option<PlayerView>>), CoreError> {
        let mut presence = self.presence.lock().expect("hub presence");
        let mutation = platform.reconnect(token)?;
        let view = mutation
            .player_views
            .iter()
            .find(|(t, _)| t == token)
            .map(|(_, view)| view.clone())
            .ok_or(CoreError::InvalidSession)?;
        let rx = self.subscribe_player(token.to_string());
        self.publish(&mutation);
        // Subscription precedes the final read, closing the snapshot gap.
        let latest = platform.player_view(token).unwrap_or(view);
        *presence.entry(token.to_string()).or_default() += 1;
        Ok((latest, rx))
    }

    pub fn disconnect_player(&self, platform: &Platform, token: &str) -> Result<(), CoreError> {
        let mut presence = self.presence.lock().expect("hub presence");
        let Some(count) = presence.get_mut(token) else {
            return Ok(());
        };
        if *count > 1 {
            *count -= 1;
            return Ok(());
        }
        presence.remove(token);
        let result = platform.disconnect(token);
        if let Ok(ref mutation) = result {
            self.publish(mutation);
        }
        self.streams.lock().expect("hub").players.remove(token);
        result?;
        Ok(())
    }
}

fn publish_latest<T: Clone>(tx: &watch::Sender<Option<T>>, next: &T, revision: impl Fn(&T) -> i64) {
    tx.send_if_modified(|current| {
        if current
            .as_ref()
            .is_some_and(|v| revision(v) >= revision(next))
        {
            return false;
        }
        *current = Some(next.clone());
        true
    });
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}
