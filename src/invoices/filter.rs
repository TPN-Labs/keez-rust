use crate::list::{Condition, OrderBy, query};
use crate::{Error, InvoiceStatus};

/// Property invoices can be sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvoiceOrderProperty {
    /// Series.
    Series,
    /// Number.
    Number,
    /// Document date.
    DocumentDate,
    /// Due date.
    DueDate,
    /// Currency code.
    CurrencyCode,
    /// Status.
    Status,
    /// Client name.
    ClientName,
    /// Partner name.
    PartnerName,
}

impl InvoiceOrderProperty {
    /// The property as Keez spells it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Series => "series",
            Self::Number => "number",
            Self::DocumentDate => "documentDate",
            Self::DueDate => "dueDate",
            Self::CurrencyCode => "currencyCode",
            Self::Status => "status",
            Self::ClientName => "clientName",
            Self::PartnerName => "partnerName",
        }
    }
}

/// Filters for [`InvoiceClient::get_all`](crate::InvoiceClient::get_all).
///
/// Conditions are combined with AND, and empty texts are left out. A text cannot
/// contain the separate word "and" in any letter case: Keez splits the filter on
/// it, so such a call fails with [`Error::Validation`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return, at least 1. Keez returns all of them by default.
    pub count: Option<u32>,
    /// Exact status.
    pub status: Option<InvoiceStatus>,
    /// Earliest invoice date, as `YYYYMMDD`.
    pub from_date: Option<u32>,
    /// Latest invoice date, as `YYYYMMDD`.
    pub to_date: Option<u32>,
    /// Exact series.
    pub series: Option<String>,
    /// Text the partner name must contain.
    pub partner_name: Option<String>,
    /// Properties to sort by, the most significant one first.
    pub order: Vec<OrderBy<InvoiceOrderProperty>>,
}

impl InvoiceFilterParams {
    pub(super) fn query(&self) -> Result<Vec<(&'static str, String)>, Error> {
        query(
            self.offset,
            self.count,
            [
                Condition {
                    field: "status",
                    target: "status",
                    value: self.status.map(|s| s.as_str().to_owned()),
                },
                Condition {
                    field: "from_date",
                    target: "documentDate[gte]",
                    value: self.from_date.map(|d| d.to_string()),
                },
                Condition {
                    field: "to_date",
                    target: "documentDate[lte]",
                    value: self.to_date.map(|d| d.to_string()),
                },
                Condition {
                    field: "series",
                    target: "series",
                    value: self.series.clone(),
                },
                Condition {
                    field: "partner_name",
                    target: "partnerName[like]",
                    value: self.partner_name.clone(),
                },
            ],
            self.order
                .iter()
                .map(|o| (o.property.as_str(), o.direction)),
        )
    }
}
