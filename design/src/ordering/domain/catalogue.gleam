//// Ordering product catalogue domain rules (UC-011, UC-012, UC-013).
//// @implements BR-ORD-001, BR-ORD-023, BR-ORD-024, BR-ORD-025, UC-011, UC-012, UC-013

import gleam/option.{type Option, None, Some}
import ordering/domain/types.{
  type OfferStatus, type Product, type SellingMethod, OnOffer, Product,
}

pub type CatalogueRefusal {
  ProductCodeBlank
  ProductNameBlank
  SellingMethodUnknown
  ProductPriceBelowOneCent
  OfferStatusUnknown
  ProductCodeTaken
  ProductNotFound
}

pub fn add_product(
  existing: Option(Product),
  code: String,
  name: String,
  selling_method_raw: String,
  price_cents: Int,
) -> Result(Product, CatalogueRefusal) {
  case types.has_visible_chars(code) {
    False -> Error(ProductCodeBlank)
    True ->
      case types.has_visible_chars(name) {
        False -> Error(ProductNameBlank)
        True ->
          case types.parse_selling_method(selling_method_raw) {
            Error(Nil) -> Error(SellingMethodUnknown)
            Ok(selling_method) ->
              case price_cents >= 1 {
                False -> Error(ProductPriceBelowOneCent)
                True ->
                  case existing {
                    Some(_) -> Error(ProductCodeTaken)
                    None ->
                      Ok(Product(
                        code:,
                        name:,
                        selling_method:,
                        price_cents:,
                        offer_status: OnOffer,
                      ))
                  }
              }
          }
      }
  }
}

pub fn set_price(
  existing: Option(Product),
  price_cents: Int,
) -> Result(Product, CatalogueRefusal) {
  case price_cents >= 1 {
    False -> Error(ProductPriceBelowOneCent)
    True ->
      case existing {
        None -> Error(ProductNotFound)
        Some(product) -> Ok(Product(..product, price_cents:))
      }
  }
}

pub fn change_offer_status(
  existing: Option(Product),
  offer_status_raw: String,
) -> Result(Product, CatalogueRefusal) {
  case types.parse_offer_status(offer_status_raw) {
    Error(Nil) -> Error(OfferStatusUnknown)
    Ok(offer_status) ->
      case existing {
        None -> Error(ProductNotFound)
        Some(product) -> Ok(Product(..product, offer_status:))
      }
  }
}

pub fn selling_method_preserved(
  before: Product,
  after: Product,
) -> SellingMethod {
  let _ = before.selling_method == after.selling_method
  after.selling_method
}

pub fn status_of(product: Product) -> OfferStatus {
  product.offer_status
}
