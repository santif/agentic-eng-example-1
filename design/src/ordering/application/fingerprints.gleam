//// Canonical SHA-256 request fingerprints for Ordering commands.
//// @implements BR-GEN-001, ADR-0003

import gleam/list
import gleam/option.{type Option, None, Some}
import ordering/domain/order.{type OrderLineInput}
import ordering/domain/types.{
  type DeliveryAddress, RequestedGrams, RequestedPieces,
}
import timekit/calendar.{type Date}
import workflow/fingerprint.{IntVal, ListVal, ObjVal, StrVal}

/// Line order is preserved because BR-ORD-012 breaks equal remainder ties by ordinal position.
/// Optional delivery_note is omitted from the fingerprint when absent (None) so retries of
/// earlier requests without a note produce the exact same SHA-256 digest.
pub fn place_order(
  delivery_date: Date,
  delivery_address: DeliveryAddress,
  delivery_note: Option(String),
  lines: List(OrderLineInput),
) -> String {
  let encoded_lines =
    list.map(lines, fn(l) {
      let qty_val = case l.requested_quantity {
        RequestedGrams(g) -> ObjVal([#("grams", IntVal(g))])
        RequestedPieces(p) -> ObjVal([#("pieces", IntVal(p))])
      }
      ObjVal([
        #("product_code", StrVal(l.product_code)),
        #("requested_quantity", qty_val),
      ])
    })
  let note_field = case delivery_note {
    Some(n) -> [#("delivery_note", StrVal(n))]
    None -> []
  }
  fingerprint.digest(
    "place-order",
    list.flatten([
      [
        #("delivery_date", StrVal(calendar.to_iso(delivery_date))),
        #(
          "delivery_address",
          ObjVal([
            #("recipient_name", StrVal(delivery_address.recipient_name)),
            #("street_and_number", StrVal(delivery_address.street_and_number)),
            #("city", StrVal(delivery_address.city)),
            #("postcode", StrVal(delivery_address.postcode)),
          ]),
        ),
        #("lines", ListVal(encoded_lines)),
      ],
      note_field,
    ]),
  )
}

pub fn cancel_order(order_number: String) -> String {
  fingerprint.digest("cancel-order", [#("order_number", StrVal(order_number))])
}

pub fn request_line_refund(
  order_number: String,
  product_code: String,
  reason: String,
) -> String {
  fingerprint.digest("request-line-refund", [
    #("order_number", StrVal(order_number)),
    #("product_code", StrVal(product_code)),
    #("reason", StrVal(reason)),
  ])
}

pub fn add_product(
  code: String,
  name: String,
  selling_method: String,
  price_cents: Int,
) -> String {
  fingerprint.digest("add-product", [
    #("code", StrVal(code)),
    #("name", StrVal(name)),
    #("selling_method", StrVal(selling_method)),
    #("price_cents", IntVal(price_cents)),
  ])
}

pub fn set_product_price(code: String, price_cents: Int) -> String {
  fingerprint.digest("set-product-price", [
    #("code", StrVal(code)),
    #("price_cents", IntVal(price_cents)),
  ])
}

pub fn change_offer_status(code: String, offer_status: String) -> String {
  fingerprint.digest("change-offer-status", [
    #("code", StrVal(code)),
    #("offer_status", StrVal(offer_status)),
  ])
}
