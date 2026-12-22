use crate::list::query;

/// Filters for [`ItemClient::get_all`](crate::ItemClient::get_all). Conditions are combined with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemFilterParams {
    /// Position of the first record to return, starting at 0.
    pub offset: Option<u32>,
    /// Number of records to return. Keez returns all of them by default.
    pub count: Option<u32>,
    /// Text the name must contain.
    pub name: Option<String>,
    /// Exact code.
    pub code: Option<String>,
    /// Active status.
    pub is_active: Option<bool>,
}

impl ItemFilterParams {
    pub(super) fn query(&self) -> Vec<(&'static str, String)> {
        query(
            self.offset,
            self.count,
            &[
                ("name[like]", self.name.clone()),
                ("code", self.code.clone()),
                ("isActive", self.is_active.map(|v| v.to_string())),
            ],
        )
    }
}
