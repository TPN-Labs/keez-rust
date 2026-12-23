use reqwest::Method;
use serde::Deserialize;

use crate::client::{KeezClient, Operation};
use crate::{Error, MeasureUnit, PaymentType};

/// Lists of IDs that Keez currently accepts. Obtained from [`KeezClient::nomenclature`].
///
/// [`MeasureUnit`] and [`PaymentType`] are fixed copies of these lists. Item categories have no
/// endpoint; see [`ItemCategory`](crate::ItemCategory).
#[derive(Debug, Clone, Copy)]
pub struct NomenclatureClient<'a> {
    pub(crate) client: &'a KeezClient,
}

// The lists are the same for every client, so the URLs have no client EID.
impl NomenclatureClient<'_> {
    /// Lists the units an item can be measured in.
    pub async fn measure_units(&self) -> Result<Vec<MeasureUnitResponse>, Error> {
        self.client
            .request(
                Operation {
                    name: "nomenclature.measure_units",
                    failure: "Failed to get measure units",
                },
                Method::GET,
                &["items", "measure-unit"],
            )
            .send()
            .await?
            .json()
    }

    /// Lists the ways an invoice can be paid.
    pub async fn payment_types(&self) -> Result<Vec<PaymentTypeResponse>, Error> {
        self.client
            .request(
                Operation {
                    name: "nomenclature.payment_types",
                    failure: "Failed to get payment types",
                },
                Method::GET,
                &["invoices", "payment-type"],
            )
            .send()
            .await?
            .json()
    }
}

/// A unit of measure, as [listed by Keez](https://app.keez.ro/help/api/data_measure_unit.html).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MeasureUnitResponse {
    /// The unit; [`MeasureUnit::Other`] if this version of the crate has no name for it.
    pub id: MeasureUnit,
    /// Romanian unit code, e.g. `Buc`.
    pub short_name: Option<String>,
    /// Romanian description, e.g. `Bucata`.
    pub description: Option<String>,
    /// English unit code, e.g. `Pcs`.
    pub short_name_en: Option<String>,
    /// English description, e.g. `Piece`.
    pub description_en: Option<String>,
    /// UN/ECE code, e.g. `H87`.
    pub un_code: Option<String>,
    /// `isAdvanced`, as sent by Keez.
    pub is_advanced: Option<bool>,
    /// Position in lists.
    pub display_order: Option<i64>,
}

/// A payment type, as [listed by Keez](https://app.keez.ro/help/api/data_payment_type.html).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PaymentTypeResponse {
    /// The payment type; [`PaymentType::Other`] if this version of the crate has no name for it.
    pub id: PaymentType,
    /// Romanian payment code, e.g. `ChitCash`.
    pub code: Option<String>,
    /// Romanian description, e.g. `Transfer bancar`.
    pub description: Option<String>,
    /// English payment code, e.g. `Bank`.
    pub code_en: Option<String>,
    /// English description, e.g. `Bank payment`.
    pub description_en: Option<String>,
    /// UN/ECE code, e.g. `42`.
    pub un_code: Option<String>,
    /// `isAdvanced`, as sent by Keez.
    pub is_advanced: Option<bool>,
    /// Position in lists.
    pub display_order: Option<i64>,
}
