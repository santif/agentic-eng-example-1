//// Shared loader for canonical JSON test fixtures in `../tests/fixtures/`.

import contract_test/manifest
import gleam/dynamic/decode
import gleam/json
import ordering/domain/order.{type OrderLineInput, OrderLineInput}
import ordering/domain/types.{
  type DeliveryAddress, DeliveryAddress, RequestedGrams, RequestedPieces,
}
import shipping/domain/shipment.{
  type PickLineInput, Grams, PickLineInput, Pieces,
}
import timekit/calendar.{type Date}
import timekit/timestamp.{type Timestamp}

pub type CustomerActor {
  CustomerActor(sub: String, email: String)
}

pub type ActorsFixture {
  ActorsFixture(
    customer: CustomerActor,
    other_customer: CustomerActor,
    merchandiser_sub: String,
    picker_sub: String,
    carrier_sub: String,
    other_carrier_sub: String,
  )
}

pub type ProductFixture {
  ProductFixture(
    code: String,
    name: String,
    selling_method: String,
    price_cents: Int,
  )
}

pub type ExpectedPlacement {
  ExpectedPlacement(
    order_number: String,
    delivery_fee_cents: Int,
    estimated_merchandise_total_cents: Int,
    estimated_total_cents: Int,
    maximum_merchandise_total_cents: Int,
    maximum_total_cents: Int,
    line_estimated_amounts_cents: List(Int),
  )
}

pub type ExpectedFinalization {
  ExpectedFinalization(
    final_merchandise_total_cents: Int,
    final_total_cents: Int,
    released_cents: Int,
    line_final_amounts_cents: List(Int),
  )
}

pub type DispatchFixture {
  DispatchFixture(tracking_number: String, handed_over_at: Timestamp)
}

pub type DeliveryFixture {
  DeliveryFixture(outcome: String, delivered_at: Timestamp)
}

pub type LineRefundFixture {
  LineRefundFixture(
    product_code: String,
    reason: String,
    expected_reference: String,
    expected_amount_cents: Int,
  )
}

pub type WorkedExampleFixture {
  WorkedExampleFixture(
    placed_at: Timestamp,
    order_cut_off: Timestamp,
    request_identifier: String,
    delivery_date: Date,
    delivery_address: DeliveryAddress,
    order_lines: List(OrderLineInput),
    expected_placement: ExpectedPlacement,
    picking_lines: List(PickLineInput),
    expected_finalization: ExpectedFinalization,
    dispatch: DispatchFixture,
    delivery: DeliveryFixture,
    line_refund: LineRefundFixture,
  )
}

pub fn load_actors() -> ActorsFixture {
  let assert Ok(raw) = manifest.read_file("../tests/fixtures/actors.json")
  let customer_d = {
    use sub <- decode.field("sub", decode.string)
    use email <- decode.field("email", decode.string)
    decode.success(CustomerActor(sub:, email:))
  }
  let sub_d = {
    use sub <- decode.field("sub", decode.string)
    decode.success(sub)
  }
  let root = {
    use customer <- decode.field("customer", customer_d)
    use other_customer <- decode.field("other_customer", customer_d)
    use merchandiser_sub <- decode.field("merchandiser", sub_d)
    use picker_sub <- decode.field("picker", sub_d)
    use carrier_sub <- decode.field("carrier", sub_d)
    use other_carrier_sub <- decode.field("other_carrier", sub_d)
    decode.success(ActorsFixture(
      customer:,
      other_customer:,
      merchandiser_sub:,
      picker_sub:,
      carrier_sub:,
      other_carrier_sub:,
    ))
  }
  let assert Ok(actors) = json.parse(raw, root)
  actors
}

pub fn load_catalogue() -> List(ProductFixture) {
  let assert Ok(raw) = manifest.read_file("../tests/fixtures/catalogue.json")
  let prod_d = {
    use code <- decode.field("code", decode.string)
    use name <- decode.field("name", decode.string)
    use selling_method <- decode.field("selling_method", decode.string)
    use price_cents <- decode.field("price_cents", decode.int)
    decode.success(ProductFixture(code:, name:, selling_method:, price_cents:))
  }
  let root = {
    use products <- decode.field("products", decode.list(prod_d))
    decode.success(products)
  }
  let assert Ok(products) = json.parse(raw, root)
  products
}

pub fn load_delivery_address() -> DeliveryAddress {
  let assert Ok(raw) =
    manifest.read_file("../tests/fixtures/delivery-address.json")
  let assert Ok(addr) = json.parse(raw, address_decoder())
  addr
}

pub fn load_worked_example() -> WorkedExampleFixture {
  let assert Ok(raw) =
    manifest.read_file("../tests/fixtures/worked-example-order.json")

  let req_qty_d =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(RequestedGrams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(RequestedPieces(p))
        },
      ],
    )
  let req_line_d = {
    use product_code <- decode.field("product_code", decode.string)
    use requested_quantity <- decode.field("requested_quantity", req_qty_d)
    decode.success(OrderLineInput(product_code:, requested_quantity:))
  }
  let order_req_d = {
    use date_str <- decode.field("delivery_date", decode.string)
    use delivery_address <- decode.field("delivery_address", address_decoder())
    use lines <- decode.field("lines", decode.list(req_line_d))
    decode.success(#(date_str, delivery_address, lines))
  }
  let exp_place_d = {
    use order_number <- decode.field("order_number", decode.string)
    use delivery_fee_cents <- decode.field("delivery_fee_cents", decode.int)
    use estimated_merchandise_total_cents <- decode.field(
      "estimated_merchandise_total_cents",
      decode.int,
    )
    use estimated_total_cents <- decode.field(
      "estimated_total_cents",
      decode.int,
    )
    use maximum_merchandise_total_cents <- decode.field(
      "maximum_merchandise_total_cents",
      decode.int,
    )
    use maximum_total_cents <- decode.field("maximum_total_cents", decode.int)
    use line_estimated_amounts_cents <- decode.field(
      "line_estimated_amounts_cents",
      decode.list(decode.int),
    )
    decode.success(ExpectedPlacement(
      order_number:,
      delivery_fee_cents:,
      estimated_merchandise_total_cents:,
      estimated_total_cents:,
      maximum_merchandise_total_cents:,
      maximum_total_cents:,
      line_estimated_amounts_cents:,
    ))
  }
  let pick_qty_d =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(Grams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(Pieces(p))
        },
      ],
    )
  let pick_line_d = {
    use product_code <- decode.field("product_code", decode.string)
    use picked_quantity <- decode.field("picked_quantity", pick_qty_d)
    decode.success(PickLineInput(product_code:, picked_quantity:))
  }
  let picking_d = {
    use lines <- decode.field("lines", decode.list(pick_line_d))
    decode.success(lines)
  }
  let exp_fin_d = {
    use final_merchandise_total_cents <- decode.field(
      "final_merchandise_total_cents",
      decode.int,
    )
    use final_total_cents <- decode.field("final_total_cents", decode.int)
    use released_cents <- decode.field("released_cents", decode.int)
    use line_final_amounts_cents <- decode.field(
      "line_final_amounts_cents",
      decode.list(decode.int),
    )
    decode.success(ExpectedFinalization(
      final_merchandise_total_cents:,
      final_total_cents:,
      released_cents:,
      line_final_amounts_cents:,
    ))
  }
  let dispatch_d = {
    use tracking_number <- decode.field("tracking_number", decode.string)
    use handed_over_str <- decode.field("handed_over_at", decode.string)
    decode.success(#(tracking_number, handed_over_str))
  }
  let delivery_d = {
    use outcome <- decode.field("outcome", decode.string)
    use delivered_str <- decode.field("delivered_at", decode.string)
    decode.success(#(outcome, delivered_str))
  }
  let refund_d = {
    use product_code <- decode.field("product_code", decode.string)
    use reason <- decode.field("reason", decode.string)
    use expected_reference <- decode.field("expected_reference", decode.string)
    use expected_amount_cents <- decode.field(
      "expected_amount_cents",
      decode.int,
    )
    decode.success(LineRefundFixture(
      product_code:,
      reason:,
      expected_reference:,
      expected_amount_cents:,
    ))
  }
  let root = {
    use placed_at_str <- decode.field("placed_at", decode.string)
    use cut_off_str <- decode.field("order_cut_off", decode.string)
    use request_identifier <- decode.field("request_identifier", decode.string)
    use order_req <- decode.field("order_request", order_req_d)
    use expected_placement <- decode.field("expected_placement", exp_place_d)
    use picking_lines <- decode.field("picking_result", picking_d)
    use expected_finalization <- decode.field(
      "expected_finalization",
      exp_fin_d,
    )
    use dispatch_raw <- decode.field("dispatch", dispatch_d)
    use delivery_raw <- decode.field("delivery", delivery_d)
    use line_refund <- decode.field("line_refund", refund_d)
    decode.success(#(
      placed_at_str,
      cut_off_str,
      request_identifier,
      order_req,
      expected_placement,
      picking_lines,
      expected_finalization,
      dispatch_raw,
      delivery_raw,
      line_refund,
    ))
  }

  let assert Ok(#(
    placed_at_str,
    cut_off_str,
    request_identifier,
    #(date_str, delivery_address, order_lines),
    expected_placement,
    picking_lines,
    expected_finalization,
    #(tracking_number, handed_over_str),
    #(outcome, delivered_str),
    line_refund,
  )) = json.parse(raw, root)

  let assert Ok(placed_at) = timestamp.parse(placed_at_str)
  let assert Ok(order_cut_off) = timestamp.parse(cut_off_str)
  let assert Ok(delivery_date) = calendar.parse(date_str)
  let assert Ok(handed_over_at) = timestamp.parse(handed_over_str)
  let assert Ok(delivered_at) = timestamp.parse(delivered_str)

  WorkedExampleFixture(
    placed_at:,
    order_cut_off:,
    request_identifier:,
    delivery_date:,
    delivery_address:,
    order_lines:,
    expected_placement:,
    picking_lines:,
    expected_finalization:,
    dispatch: DispatchFixture(tracking_number:, handed_over_at:),
    delivery: DeliveryFixture(outcome:, delivered_at:),
    line_refund:,
  )
}

fn address_decoder() -> decode.Decoder(DeliveryAddress) {
  use recipient_name <- decode.field("recipient_name", decode.string)
  use street_and_number <- decode.field("street_and_number", decode.string)
  use city <- decode.field("city", decode.string)
  use postcode <- decode.field("postcode", decode.string)
  decode.success(DeliveryAddress(
    recipient_name:,
    street_and_number:,
    city:,
    postcode:,
  ))
}
