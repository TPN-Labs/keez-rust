use crate::list::query;

/// Filters for [`InvoiceClient::get_all`](crate::InvoiceClient::get_all). Conditions are combined with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvoiceFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return. Keez returns all of them by default.
    pub count: Option<u32>,
    /// `Draft`, `Valid` or `Cancelled`.
    pub status: Option<String>,
    /// Earliest invoice date, as `YYYYMMDD`.
    pub from_date: Option<u32>,
    /// Latest invoice date, as `YYYYMMDD`.
    pub to_date: Option<u32>,
    /// Exact series.
    pub series: Option<String>,
    /// Text the partner name must contain.
    pub partner_name: Option<String>,
}

impl InvoiceFilterParams {
    pub(super) fn query(&self) -> Vec<(&'static str, String)> {
        query(
            self.offset,
            self.count,
            &[
                ("status", self.status.clone()),
                ("documentDate[gte]", self.from_date.map(|d| d.to_string())),
                ("documentDate[lte]", self.to_date.map(|d| d.to_string())),
                ("series", self.series.clone()),
                ("partnerName[like]", self.partner_name.clone()),
            ],
        )
    }
}
