use super::{Json, ProblemDetailsResponse, RuntimeRequest, bad_request};
use crate::api::stream::strict_json::StrictValue;
use axum::extract::{FromRequest, Request, rejection::JsonRejection};

use crate::wire::scoped::{Repository, VALID_REQUEST, Version};

pub(crate) struct ValidatedRequest(
    pub(super) RuntimeRequest,
    pub(super) Version,
    pub(super) Option<Repository>,
);

impl<S: Send + Sync> FromRequest<S> for ValidatedRequest {
    type Rejection = ProblemDetailsResponse;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        // Keep the framework's JSON media checks and the router's body limit.
        // The inner visitor sees every decoded key before any map can lose it.
        let (version, validator) = if request.uri().path().starts_with("/v2/") {
            (Version::V2, &*VALID_REQUEST)
        } else {
            (Version::V1, &*crate::wire::REQUEST)
        };
        let Json(StrictValue(mut value)) = Json::<StrictValue>::from_request(request, state)
            .await
            .map_err(|error| match error {
                JsonRejection::JsonDataError(_) => bad_request("duplicate_json_key"),
                JsonRejection::JsonSyntaxError(_) => bad_request("invalid_json"),
                JsonRejection::MissingJsonContentType(_) => {
                    ProblemDetailsResponse::from_reason(error.status(), "unsupported_media_type")
                }
                _ => ProblemDetailsResponse::from_reason(error.status(), "invalid_request_body"),
            })?;
        if !validator.is_valid(&value)
            || value.get("task_id").and_then(|id| id.as_str()) == Some("")
        {
            return Err(bad_request("invalid_request"));
        }
        let scope = value
            .as_object_mut()
            .and_then(|v| v.remove("repository_scope"))
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| bad_request("invalid_request"))?;
        serde_json::from_value(value)
            .map(|request| Self(request, version, scope))
            .map_err(|_| bad_request("invalid_request"))
    }
}
