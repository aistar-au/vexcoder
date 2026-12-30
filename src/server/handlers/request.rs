use super::{Json, ProblemDetailsResponse, RuntimeRequest, bad_request};
use crate::api::stream::strict_json::StrictValue;
use axum::extract::{FromRequest, Request, rejection::JsonRejection};

pub(crate) struct ValidatedRequest(pub(super) RuntimeRequest);

impl<S: Send + Sync> FromRequest<S> for ValidatedRequest {
    type Rejection = ProblemDetailsResponse;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        // Keep the framework's JSON media checks and the router's body limit.
        // The inner visitor sees every decoded key before any map can lose it.
        let Json(StrictValue(value)) = Json::<StrictValue>::from_request(request, state)
            .await
            .map_err(|error| match error {
                JsonRejection::JsonDataError(_) => bad_request("duplicate_json_key"),
                JsonRejection::JsonSyntaxError(_) => bad_request("invalid_json"),
                JsonRejection::MissingJsonContentType(_) => {
                    ProblemDetailsResponse::from_reason(error.status(), "unsupported_media_type")
                }
                _ => ProblemDetailsResponse::from_reason(error.status(), "invalid_request_body"),
            })?;
        if !crate::wire::REQUEST.is_valid(&value)
            || value.get("task_id").and_then(|id| id.as_str()) == Some("")
        {
            return Err(bad_request("invalid_request"));
        }
        serde_json::from_value(value)
            .map(Self)
            .map_err(|_| bad_request("invalid_request"))
    }
}
