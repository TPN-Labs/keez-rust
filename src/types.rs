use std::fmt;

use serde::{Deserialize, Serialize, Serializer};

macro_rules! id_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident = $id:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "u32", into = "u32")]
        #[non_exhaustive]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)*
            /// An ID this version of the crate has no name for.
            Other(u32),
        }

        impl From<u32> for $name {
            fn from(id: u32) -> Self {
                match id {
                    $($id => Self::$variant,)*
                    other => Self::Other(other),
                }
            }
        }

        impl From<$name> for u32 {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => $id,)*
                    $name::Other(id) => id,
                }
            }
        }
    };
}

id_enum! {
    /// How an invoice is paid.
    ///
    /// See Keez's [payment type list](https://app.keez.ro/help/api/data_payment_type.html).
    PaymentType {
        /// Cash, with fiscal receipt.
        Cash = 1,
        /// Card, with fiscal receipt.
        Card = 2,
        /// Bank transfer.
        BankTransfer = 3,
        /// Cash, with a non-fiscal receipt (chitanță).
        CashReceipt = 4,
        /// Cash on delivery (ramburs).
        CashOnDelivery = 5,
        /// Online payment processor (PayU, Netopia, euPlătesc).
        CardOnline = 6,
        /// Distribution and payment platform (eMAG).
        CardPlatforms = 7,
        /// Holiday voucher, card.
        HolidayVoucherCard = 8,
        /// Holiday voucher, ticket.
        HolidayVoucherTicket = 9,
    }
}

id_enum! {
    /// Unit an item is measured in.
    ///
    /// See Keez's [measure unit list](https://app.keez.ro/help/api/data_measure_unit.html). There is
    /// no ID 21. Keez returns IDs 28 to 31, but does not list them on that page.
    #[derive(Default)]
    MeasureUnit {
        /// Piece (bucată).
        #[default]
        Piece = 1,
        /// Man-month (lună om).
        ManMonth = 2,
        /// Year.
        Year = 3,
        /// Day.
        Day = 4,
        /// Hour.
        Hour = 5,
        /// Kilogram.
        Kilogram = 6,
        /// Kilometer.
        Kilometer = 7,
        /// Kilowatt-hour.
        KilowattHour = 8,
        /// Kilowatt.
        Kilowatt = 9,
        /// Meter.
        Meter = 10,
        /// Liter.
        Liter = 11,
        /// Minute.
        Minute = 12,
        /// Month.
        Month = 13,
        /// Square meter.
        SquareMeter = 14,
        /// US fluid ounce.
        FluidOunce = 15,
        /// Pair.
        Pair = 16,
        /// Quarter of a year.
        Quarter = 17,
        /// Tonne (metric).
        Tonne = 18,
        /// Week.
        Week = 19,
        /// Cubic meter.
        CubicMeter = 20,
        /// Box.
        Box = 22,
        /// Page.
        Page = 23,
        /// Roll.
        Roll = 24,
        /// Sheet.
        Sheet = 25,
        /// Drum.
        Drum = 26,
        /// Set.
        Set = 27,
        /// Word.
        Word = 28,
        /// Gram.
        Gram = 29,
        /// Thousand pieces.
        ThousandPieces = 30,
        /// Linear meter.
        LinearMeter = 31,
    }
}

macro_rules! code_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident = $code:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
        #[serde(from = "String")]
        #[non_exhaustive]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)*
            /// A code this version of the crate has no name for.
            Other(String),
        }

        impl $name {
            /// The code Keez uses.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $code,)*
                    Self::Other(code) => code,
                }
            }
        }

        impl From<&str> for $name {
            fn from(code: &str) -> Self {
                match code {
                    $($code => Self::$variant,)*
                    other => Self::Other(other.to_owned()),
                }
            }
        }

        impl From<String> for $name {
            fn from(code: String) -> Self {
                Self::from(code.as_str())
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

code_enum! {
    /// Category of an item. It determines the VAT rate Keez applies when the item is invoiced.
    ///
    /// See Keez's [item category list](https://app.keez.ro/help/api/item_categories.html).
    ItemCategory {
        /// `PCKG`: Ambalaje.
        Pckg = "PCKG",
        /// `DISCOUNT_19`: Discount commercial ulterior (TVA Standard).
        Discount19 = "DISCOUNT_19",
        /// `MISC`: Altele.
        Misc = "MISC",
        /// `GRNT`: Garantie.
        Grnt = "GRNT",
        /// `GOODS_NONFOOD`: Bunuri non-alimentare.
        GoodsNonfood = "GOODS_NONFOOD",
        /// `FINPROD_NONFOOD`: Bunuri non-alimentare (productie proprie).
        FinprodNonfood = "FINPROD_NONFOOD",
        /// `SEMPROD`: Semifabricate.
        Semprod = "SEMPROD",
        /// `REZPROD`: Produse reziduale.
        Rezprod = "REZPROD",
        /// `MISCSRV`: Servicii diverse.
        Miscsrv = "MISCSRV",
        /// `CONSTRSRV`: Servicii constructii.
        Constrsrv = "CONSTRSRV",
        /// `DELIVERYSRV`: Servicii transport.
        Deliverysrv = "DELIVERYSRV",
        /// `ITSRV`: Servicii it si similare (scutite impozit).
        Itsrv = "ITSRV",
        /// `RENT`: Chirie.
        Rent = "RENT",
        /// `GOODS_FOOD`: Bunuri alimentare.
        GoodsFood = "GOODS_FOOD",
        /// `GOODS_ALCO`: Bauturi alcoolice.
        GoodsAlco = "GOODS_ALCO",
        /// `GOODS_REALES_SPECIAL`: Locuinte si asimilate - TVA redus.
        GoodsRealesSpecial = "GOODS_REALES_SPECIAL",
        /// `GOODS_REALES_STD`: Locuinte si asimilate - TVA standard.
        GoodsRealesStd = "GOODS_REALES_STD",
        /// `GOODS_BOOK`: Manuale, Carti, ziare, reviste etc.
        GoodsBook = "GOODS_BOOK",
        /// `GOODS_PROSTHETICS`: Proteze non-dentare.
        GoodsProsthetics = "GOODS_PROSTHETICS",
        /// `GOODS_ORTHO`: Produse ortopedice.
        GoodsOrtho = "GOODS_ORTHO",
        /// `GOODS_PHARM`: Medicamente.
        GoodsPharm = "GOODS_PHARM",
        /// `GOODS_FERT`: Ingrasaminte, pesticide etc.
        GoodsFert = "GOODS_FERT",
        /// `FINPROD_FOOD`: Bunuri alimentare (productie proprie).
        FinprodFood = "FINPROD_FOOD",
        /// `FINPROD_ALCO`: Bauturi alcoolice (productie proprie).
        FinprodAlco = "FINPROD_ALCO",
        /// `FINPROD_REALES_SPECIAL`: Locuinte si asimilate - TVA redus (productie proprie).
        FinprodRealesSpecial = "FINPROD_REALES_SPECIAL",
        /// `FINPROD_REALES_STD`: Locuinte si asimilate - TVA standard (productie proprie).
        FinprodRealesStd = "FINPROD_REALES_STD",
        /// `FINPROD_BOOK`: Manuale, Carti, ziare, reviste etc. (productie proprie).
        FinprodBook = "FINPROD_BOOK",
        /// `FINPROD_PROSTHETICS`: Proteze non-dentare (productie proprie).
        FinprodProsthetics = "FINPROD_PROSTHETICS",
        /// `FINPROD_ORTHO`: Produse ortopedice (productie proprie).
        FinprodOrtho = "FINPROD_ORTHO",
        /// `FINPROD_PHARM`: Medicamente (productie proprie).
        FinprodPharm = "FINPROD_PHARM",
        /// `FINPROD_FERT`: Ingrasaminte, pesticide etc. (productie proprie).
        FinprodFert = "FINPROD_FERT",
        /// `SRV_ELECTR`: Servicii electronice.
        SrvElectr = "SRV_ELECTR",
        /// `SRV_WATER`: Livrare apa potabila si similare.
        SrvWater = "SRV_WATER",
        /// `DISCOUNT_9`: Discount commercial ulterior (TVA redus 9%).
        Discount9 = "DISCOUNT_9",
        /// `DISCOUNT_5`: Discount commercial ulterior (TVA redus 5%).
        Discount5 = "DISCOUNT_5",
        /// `PEN`: Penalizare.
        Pen = "PEN",
        /// `SRV_ACCOM`: Servicii turistice si de catering.
        SrvAccom = "SRV_ACCOM",
        /// `UTILRECHARGE`: Refacturare utilitati.
        Utilrecharge = "UTILRECHARGE",
        /// `RECHARGE_VAT0`: Refacturare (TVA 0).
        RechargeVat0 = "RECHARGE_VAT0",
        /// `GOODS_TICKETS`: Bilete spectacole.
        GoodsTickets = "GOODS_TICKETS",
        /// `GOODS_W_VAT`: Bunuri non-vama.
        GoodsWVat = "GOODS_W_VAT",
        /// `BOOKS_W_VAT`: Carti non-vama.
        BooksWVat = "BOOKS_W_VAT",
        /// `SRV_W_VAT`: Servicii non-vama.
        SrvWVat = "SRV_W_VAT",
        /// `RENT_WO_VAT`: Chirie (fără TVA).
        RentWoVat = "RENT_WO_VAT",
        /// `JANSRV`: Servicii curatenie.
        Jansrv = "JANSRV",
    }
}

/// Status of an invoice.
///
/// Keez documents `Cancelled`, but returns and matches only `Canceled`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvoiceStatus {
    /// Draft.
    Draft,
    /// Valid.
    Valid,
    /// Canceled.
    Canceled,
}

impl InvoiceStatus {
    /// The status as Keez spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Valid => "Valid",
            Self::Canceled => "Canceled",
        }
    }
}
