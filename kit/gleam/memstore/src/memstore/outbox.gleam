//// Ordered transactional outbox model and relay drain helper.

import gleam/list

pub type OutboxEntry {
  OutboxEntry(
    position: Int,
    event_id: String,
    topic: String,
    key: String,
    payload: String,
    published: Bool,
  )
}

pub type Outbox {
  Outbox(next_position: Int, entries: List(OutboxEntry))
}

pub fn new() -> Outbox {
  Outbox(next_position: 1, entries: [])
}

/// Appends one unpublished event entry at the next monotonic position.
pub fn append(
  outbox: Outbox,
  event_id: String,
  topic: String,
  key: String,
  payload: String,
) -> Outbox {
  let entry =
    OutboxEntry(
      position: outbox.next_position,
      event_id:,
      topic:,
      key:,
      payload:,
      published: False,
    )
  Outbox(
    next_position: outbox.next_position + 1,
    entries: list.append(outbox.entries, [entry]),
  )
}

/// Returns all unpublished entries in ascending `position` order.
pub fn unpublished(outbox: Outbox) -> List(OutboxEntry) {
  list.filter(outbox.entries, fn(entry) { !entry.published })
}

/// Marks the entry at `position` as published.
pub fn mark_published(outbox: Outbox, position: Int) -> Outbox {
  let updated =
    list.map(outbox.entries, fn(entry) {
      case entry.position == position {
        True -> OutboxEntry(..entry, published: True)
        False -> entry
      }
    })
  Outbox(..outbox, entries: updated)
}

/// Relays all unpublished entries in order, stopping immediately on the first publish error.
pub fn drain(
  read_unpublished: fn() -> Result(List(OutboxEntry), String),
  publish: fn(OutboxEntry) -> Result(Nil, String),
  mark: fn(Int) -> Result(Nil, String),
) -> Result(Int, String) {
  case read_unpublished() {
    Error(reason) -> Error(reason)
    Ok(entries) -> do_drain(entries, publish, mark, 0)
  }
}

fn do_drain(
  entries: List(OutboxEntry),
  publish: fn(OutboxEntry) -> Result(Nil, String),
  mark: fn(Int) -> Result(Nil, String),
  count: Int,
) -> Result(Int, String) {
  case entries {
    [] -> Ok(count)
    [entry, ..rest] ->
      case publish(entry) {
        Error(reason) -> Error(reason)
        Ok(Nil) ->
          case mark(entry.position) {
            Error(reason) -> Error(reason)
            Ok(Nil) -> do_drain(rest, publish, mark, count + 1)
          }
      }
  }
}
