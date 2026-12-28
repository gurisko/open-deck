// Copyright (C) 2026  Braiins Forge s.r.o.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// Braiins Systems s.r.o. and Braiins Forge s.r.o. each reserve the right
// to grant any party a license to this program, or any part thereof,
// under any terms, and such a grant shall be considered distinct from
// the grant above.

//! The alarm service is mounted only on hardware with an alarm controller.

use std::sync::Arc;

use bmc_grpc::web::{AddAlarmRequest, AlarmServiceClient, SetAlarmEnabledRequest, SetAlarmRequest};
use bmc_platform::{HardwareProfile, Product};
use bmc_shared_utils::typography::NBSP;
use buffa_types::google::protobuf::{Empty, StringValue};
use connectrpc::{ConnectError, ErrorCode, Router};

use super::super::intl::default_formats;
use super::super::{
    alarm::{ALARM_NAME_MAX_BYTES, AlarmService},
    gated,
};
use super::{field_violations, grpc, grpc_web, transport};
use crate::alarm::{AlarmController, tests::supported_alarm_controller};
use crate::i18n::OfferedLists;
use crate::test_support::{StubSession, StubSessionManager};

fn alarm_router(alarm_controller: Option<AlarmController>) -> axum::Router {
    let mut router = Router::new();
    if let Some(alarm_controller) = alarm_controller {
        router = router.add_service(Arc::new(AlarmService::new(
            alarm_controller,
            default_formats(),
        )));
    }
    gated(
        router,
        Arc::new(StubSessionManager),
        HardwareProfile::for_product(Product::Bmc100).capabilities(),
        OfferedLists::unset(),
    )
}

#[tokio::test]
async fn unregistered_alarm_service_methods_are_unimplemented() {
    let client = AlarmServiceClient::new(transport(alarm_router(None)), grpc_web());

    let results: Vec<(&str, Result<(), ConnectError>)> = vec![
        (
            "GetAlarmInfo",
            client.get_alarm_info(Empty::default()).await.map(|_| ()),
        ),
        (
            "ListAlarms",
            client.list_alarms(Empty::default()).await.map(|_| ()),
        ),
        (
            "AddAlarm",
            client
                .add_alarm(AddAlarmRequest::default())
                .await
                .map(|_| ()),
        ),
        (
            "SetAlarm",
            client
                .set_alarm(SetAlarmRequest::default())
                .await
                .map(|_| ()),
        ),
        (
            "DeleteAlarm",
            client
                .delete_alarm(StringValue::default())
                .await
                .map(|_| ()),
        ),
        (
            "SetAlarmEnabled",
            client
                .set_alarm_enabled(SetAlarmEnabledRequest::default())
                .await
                .map(|_| ()),
        ),
    ];

    for (method, result) in results {
        let error = result.expect_err("an unmounted alarm method answers with an error");
        assert_eq!(error.code, ErrorCode::Unimplemented, "{method}");
    }
}

/// `router` as the session layer leaves it for a logged-in caller,
/// with the session [`StubSessionManager`] reads rather than `with_session`'s.
fn logged_in(router: axum::Router) -> axum::Router {
    router.layer(axum::middleware::map_request(
        |mut request: axum::extract::Request| async move {
            request.extensions_mut().insert(StubSession);
            request
        },
    ))
}

#[tokio::test]
async fn an_over_long_alarm_name_is_refused_with_the_size_allowed() {
    assert_eq!(
        ALARM_NAME_MAX_BYTES, 256,
        "the expected reason below spells out the limit"
    );
    let (_temp, _timezone_sender, alarm_controller) =
        supported_alarm_controller(Product::Bmc100).await;
    let router = logged_in(alarm_router(Some(alarm_controller)));

    let error = AlarmServiceClient::new(transport(router), grpc_web())
        .add_alarm(AddAlarmRequest {
            name: "x".repeat(ALARM_NAME_MAX_BYTES + 1),
            time: "07:00".to_owned(),
            ..AddAlarmRequest::default()
        })
        .await
        .expect_err("an over-long name is refused");

    let name = field_violations(&error)
        .into_iter()
        .find(|violation| violation.field == "name")
        .expect("BUG: the name is among the refused fields");
    assert_eq!(
        name.description,
        format!("The alarm name must be at most 256{NBSP}B long.")
    );
}

#[tokio::test]
async fn registered_alarm_service_is_behind_authentication() {
    let (_temp, _timezone_sender, alarm_controller) =
        supported_alarm_controller(Product::Bmc100).await;
    let router = alarm_router(Some(alarm_controller));

    for (protocol, config) in [("gRPC", grpc()), ("gRPC-Web", grpc_web())] {
        let error = AlarmServiceClient::new(transport(router.clone()), config)
            .get_alarm_info(Empty::default())
            .await
            .expect_err("a call without a session is refused");

        assert_eq!(error.code, ErrorCode::Unauthenticated, "{protocol}");
        assert_eq!(
            error.message.as_deref(),
            Some("Missing or invalid session!"),
            "{protocol}"
        );
    }
}
