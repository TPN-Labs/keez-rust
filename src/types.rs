use serde::{Deserialize, Serialize};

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
        /// Meal voucher. Known to `keez-node`, but absent from Keez's public list.
        MealVoucher = 10,
    }
}

id_enum! {
    /// Unit an item is measured in.
    ///
    /// See Keez's [measure unit list](https://app.keez.ro/help/api/data_measure_unit.html).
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
        /// Metric ton.
        Ton = 18,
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
    }
}
