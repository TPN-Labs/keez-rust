use keez_invoicing::{InvoiceStatus, ItemCategory, MeasureUnit, PaymentType};
use serde_json::{from_value, json, to_value};

/// The table in keez-node's README. A wrong ID is never rejected by Keez: it silently puts the
/// wrong unit on fiscal documents.
const MEASURE_UNITS: [(MeasureUnit, u32); 30] = [
    (MeasureUnit::Piece, 1),
    (MeasureUnit::ManMonth, 2),
    (MeasureUnit::Year, 3),
    (MeasureUnit::Day, 4),
    (MeasureUnit::Hour, 5),
    (MeasureUnit::Kilogram, 6),
    (MeasureUnit::Kilometer, 7),
    (MeasureUnit::KilowattHour, 8),
    (MeasureUnit::Kilowatt, 9),
    (MeasureUnit::Meter, 10),
    (MeasureUnit::Liter, 11),
    (MeasureUnit::Minute, 12),
    (MeasureUnit::Month, 13),
    (MeasureUnit::SquareMeter, 14),
    (MeasureUnit::FluidOunce, 15),
    (MeasureUnit::Pair, 16),
    (MeasureUnit::Quarter, 17),
    (MeasureUnit::Tonne, 18),
    (MeasureUnit::Week, 19),
    (MeasureUnit::CubicMeter, 20),
    (MeasureUnit::Box, 22),
    (MeasureUnit::Page, 23),
    (MeasureUnit::Roll, 24),
    (MeasureUnit::Sheet, 25),
    (MeasureUnit::Drum, 26),
    (MeasureUnit::Set, 27),
    (MeasureUnit::Word, 28),
    (MeasureUnit::Gram, 29),
    (MeasureUnit::ThousandPieces, 30),
    (MeasureUnit::LinearMeter, 31),
];

/// The table in keez-node's README.
const PAYMENT_TYPES: [(PaymentType, u32); 9] = [
    (PaymentType::Cash, 1),
    (PaymentType::Card, 2),
    (PaymentType::BankTransfer, 3),
    (PaymentType::CashReceipt, 4),
    (PaymentType::CashOnDelivery, 5),
    (PaymentType::CardOnline, 6),
    (PaymentType::CardPlatforms, 7),
    (PaymentType::HolidayVoucherCard, 8),
    (PaymentType::HolidayVoucherTicket, 9),
];

/// The codes on <https://app.keez.ro/help/api/item_categories.html>.
const ITEM_CATEGORIES: [(ItemCategory, &str); 45] = [
    (ItemCategory::Pckg, "PCKG"),
    (ItemCategory::Discount19, "DISCOUNT_19"),
    (ItemCategory::Misc, "MISC"),
    (ItemCategory::Grnt, "GRNT"),
    (ItemCategory::GoodsNonfood, "GOODS_NONFOOD"),
    (ItemCategory::FinprodNonfood, "FINPROD_NONFOOD"),
    (ItemCategory::Semprod, "SEMPROD"),
    (ItemCategory::Rezprod, "REZPROD"),
    (ItemCategory::Miscsrv, "MISCSRV"),
    (ItemCategory::Constrsrv, "CONSTRSRV"),
    (ItemCategory::Deliverysrv, "DELIVERYSRV"),
    (ItemCategory::Itsrv, "ITSRV"),
    (ItemCategory::Rent, "RENT"),
    (ItemCategory::GoodsFood, "GOODS_FOOD"),
    (ItemCategory::GoodsAlco, "GOODS_ALCO"),
    (ItemCategory::GoodsRealesSpecial, "GOODS_REALES_SPECIAL"),
    (ItemCategory::GoodsRealesStd, "GOODS_REALES_STD"),
    (ItemCategory::GoodsBook, "GOODS_BOOK"),
    (ItemCategory::GoodsProsthetics, "GOODS_PROSTHETICS"),
    (ItemCategory::GoodsOrtho, "GOODS_ORTHO"),
    (ItemCategory::GoodsPharm, "GOODS_PHARM"),
    (ItemCategory::GoodsFert, "GOODS_FERT"),
    (ItemCategory::FinprodFood, "FINPROD_FOOD"),
    (ItemCategory::FinprodAlco, "FINPROD_ALCO"),
    (ItemCategory::FinprodRealesSpecial, "FINPROD_REALES_SPECIAL"),
    (ItemCategory::FinprodRealesStd, "FINPROD_REALES_STD"),
    (ItemCategory::FinprodBook, "FINPROD_BOOK"),
    (ItemCategory::FinprodProsthetics, "FINPROD_PROSTHETICS"),
    (ItemCategory::FinprodOrtho, "FINPROD_ORTHO"),
    (ItemCategory::FinprodPharm, "FINPROD_PHARM"),
    (ItemCategory::FinprodFert, "FINPROD_FERT"),
    (ItemCategory::SrvElectr, "SRV_ELECTR"),
    (ItemCategory::SrvWater, "SRV_WATER"),
    (ItemCategory::Discount9, "DISCOUNT_9"),
    (ItemCategory::Discount5, "DISCOUNT_5"),
    (ItemCategory::Pen, "PEN"),
    (ItemCategory::SrvAccom, "SRV_ACCOM"),
    (ItemCategory::Utilrecharge, "UTILRECHARGE"),
    (ItemCategory::RechargeVat0, "RECHARGE_VAT0"),
    (ItemCategory::GoodsTickets, "GOODS_TICKETS"),
    (ItemCategory::GoodsWVat, "GOODS_W_VAT"),
    (ItemCategory::BooksWVat, "BOOKS_W_VAT"),
    (ItemCategory::SrvWVat, "SRV_W_VAT"),
    (ItemCategory::RentWoVat, "RENT_WO_VAT"),
    (ItemCategory::Jansrv, "JANSRV"),
];

#[test]
fn measure_units_round_trip_as_their_keez_id() {
    for (unit, id) in MEASURE_UNITS {
        assert_eq!(to_value(unit).unwrap(), json!(id));
        assert_eq!(from_value::<MeasureUnit>(json!(id)).unwrap(), unit);
    }
}

#[test]
fn payment_types_round_trip_as_their_keez_id() {
    for (payment_type, id) in PAYMENT_TYPES {
        assert_eq!(to_value(payment_type).unwrap(), json!(id));
        assert_eq!(from_value::<PaymentType>(json!(id)).unwrap(), payment_type);
    }
}

#[test]
fn ids_outside_the_keez_lists_are_kept_as_other() {
    for id in (0..100).filter(|id| MEASURE_UNITS.iter().all(|(_, known)| known != id)) {
        let unit: MeasureUnit = from_value(json!(id)).unwrap();
        assert_eq!(unit, MeasureUnit::Other(id));
        assert_eq!(to_value(unit).unwrap(), json!(id));
    }
    for id in (0..100).filter(|id| PAYMENT_TYPES.iter().all(|(_, known)| known != id)) {
        let payment_type: PaymentType = from_value(json!(id)).unwrap();
        assert_eq!(payment_type, PaymentType::Other(id));
        assert_eq!(to_value(payment_type).unwrap(), json!(id));
    }
}

#[test]
fn item_categories_round_trip_as_their_keez_code() {
    for (category, code) in ITEM_CATEGORIES {
        assert_eq!(to_value(&category).unwrap(), json!(code));
        assert_eq!(from_value::<ItemCategory>(json!(code)).unwrap(), category);
    }
}

#[test]
fn item_categories_convert_from_and_to_strings() {
    for (category, code) in ITEM_CATEGORIES {
        assert_eq!(ItemCategory::from(code), category);
        assert_eq!(ItemCategory::from(code.to_owned()), category);
        assert_eq!(category.as_str(), code);
        assert_eq!(category.to_string(), code);
    }
}

#[test]
fn an_unknown_item_category_is_kept_as_other() {
    // Codes are matched exactly, so another letter case is unknown too.
    for code in ["NEW_CATEGORY", "miscsrv", ""] {
        let category: ItemCategory = from_value(json!(code)).unwrap();
        assert_eq!(category, ItemCategory::Other(code.to_owned()));
        assert_eq!(category.as_str(), code);
        assert_eq!(category.to_string(), code);
        assert_eq!(to_value(&category).unwrap(), json!(code));
    }
}

#[test]
fn invoice_statuses_use_the_spelling_keez_returns() {
    assert_eq!(InvoiceStatus::Draft.as_str(), "Draft");
    assert_eq!(InvoiceStatus::Valid.as_str(), "Valid");
    assert_eq!(InvoiceStatus::Canceled.as_str(), "Canceled");
}
