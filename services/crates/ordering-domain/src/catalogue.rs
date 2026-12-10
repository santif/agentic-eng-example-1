//! Ordering product catalogue aggregate and pure decisions (UC-011, UC-012, UC-013).
//! @implements BR-ORD-001, BR-ORD-023, BR-ORD-024, BR-ORD-025, UC-011, UC-012, UC-013

use crate::types::{OfferStatus, Product, SellingMethod, has_visible_chars};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogueRefusal {
    ProductCodeBlank,
    ProductNameBlank,
    SellingMethodUnknown,
    ProductPriceBelowOneCent,
    OfferStatusUnknown,
    ProductCodeTaken,
    ProductNotFound,
}

/// UC-011 Add a product.
pub fn add_product(
    existing: Option<&Product>,
    code: &str,
    name: &str,
    selling_method_raw: &str,
    price_cents: i64,
) -> Result<Product, CatalogueRefusal> {
    if !has_visible_chars(code) {
        return Err(CatalogueRefusal::ProductCodeBlank);
    }
    if !has_visible_chars(name) {
        return Err(CatalogueRefusal::ProductNameBlank);
    }
    let selling_method =
        SellingMethod::parse(selling_method_raw).ok_or(CatalogueRefusal::SellingMethodUnknown)?;
    if price_cents < 1 {
        return Err(CatalogueRefusal::ProductPriceBelowOneCent);
    }
    if existing.is_some() {
        return Err(CatalogueRefusal::ProductCodeTaken);
    }
    Ok(Product {
        code: code.to_owned(),
        version: 1,
        name: name.to_owned(),
        selling_method,
        price_cents,
        offer_status: OfferStatus::OnOffer,
    })
}

/// UC-012 Set a product price.
pub fn set_price(
    existing: Option<&Product>,
    price_cents: i64,
) -> Result<Product, CatalogueRefusal> {
    if price_cents < 1 {
        return Err(CatalogueRefusal::ProductPriceBelowOneCent);
    }
    let prod = existing.ok_or(CatalogueRefusal::ProductNotFound)?;
    let mut updated = prod.clone();
    updated.price_cents = price_cents;
    updated.version += 1;
    Ok(updated)
}

/// UC-013 Change product offer status.
pub fn change_offer_status(
    existing: Option<&Product>,
    offer_status_raw: &str,
) -> Result<Product, CatalogueRefusal> {
    let offer_status =
        OfferStatus::parse(offer_status_raw).ok_or(CatalogueRefusal::OfferStatusUnknown)?;
    let prod = existing.ok_or(CatalogueRefusal::ProductNotFound)?;
    let mut updated = prod.clone();
    updated.offer_status = offer_status;
    updated.version += 1;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_catalogue_invariants_and_immutability_of_selling_method() {
        assert_eq!(
            add_product(None, "   ", "Pears", "weighed", 201),
            Err(CatalogueRefusal::ProductCodeBlank)
        );
        assert_eq!(
            add_product(None, "PEAR-CONF", "   ", "weighed", 201),
            Err(CatalogueRefusal::ProductNameBlank)
        );
        assert_eq!(
            add_product(None, "PEAR-CONF", "Pears", "by box", 201),
            Err(CatalogueRefusal::SellingMethodUnknown)
        );
        assert_eq!(
            add_product(None, "PEAR-CONF", "Pears", "weighed", 0),
            Err(CatalogueRefusal::ProductPriceBelowOneCent)
        );
        let p = add_product(None, "PEAR-CONF", "Pears", "weighed", 201).unwrap();
        assert_eq!(
            add_product(Some(&p), "PEAR-CONF", "Pears", "unit", 201),
            Err(CatalogueRefusal::ProductCodeTaken)
        );
        let p2 = set_price(Some(&p), 249).unwrap();
        assert_eq!(p2.price_cents, 249);
        assert_eq!(p2.selling_method, SellingMethod::Weighed);
        let p3 = change_offer_status(Some(&p2), "withdrawn").unwrap();
        assert_eq!(p3.offer_status, OfferStatus::Withdrawn);
        assert_eq!(set_price(None, 100), Err(CatalogueRefusal::ProductNotFound));
    }
}
