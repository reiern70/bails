//! The MCP server of the application bails-crudifier wrote for a MySQL or MariaDB database (#1253): records are listed,
//! searched, read, created, edited and deleted, with their values checked and capped, no secret given, and every write
//! in the audit log.

mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};

use serde_json::{Value, json};
use shop_admin::mcp;
use sqlx::mysql::MySqlPool;

const ADMIN: &str = "admin-0123456789abcdef0123456789abcdef";
const READER: &str = "reader-0123456789abcdef0123456789abcdef";

/// The server on the shop, in a new database `name`, whose agents may make `writes`.
async fn serve(name: &str, writes: &str) -> (SocketAddr, MySqlPool) {
    let pool = common::shop(name).await;
    let rights = common::rights();
    let tokens = mcp::Tokens::new(&format!("admin:{ADMIN}, reader:{READER}"), &rights).unwrap();
    let router = mcp::router(&pool, &rights, &[], tokens, mcp::writes(writes).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await });
    (address, pool)
}

/// Posts `body` with the lines `headers`; the status of the answer, and its body.
async fn post(address: SocketAddr, headers: String, body: String) -> (u16, String) {
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(
            stream,
            "POST /mcp HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n{headers}\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), body.to_owned())
    })
    .await
    .unwrap()
}

/// The answer to the request `method` of the agent of `token`.
async fn ask(address: SocketAddr, token: &str, method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let (status, body) = post(address, format!("Authorization: Bearer {token}\r\n"), body.to_string()).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// What the tool `name` gives the agent of `token`, or the text of its error.
async fn call(address: SocketAddr, token: &str, name: &str, arguments: Value) -> Result<Value, String> {
    let answer = ask(
        address,
        token,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
    .await;
    let Some(text) = answer["result"]["content"][0]["text"].as_str() else {
        return Err(answer["error"]["message"].as_str().unwrap().to_owned());
    };
    if answer["result"]["isError"] == true {
        return Err(text.to_owned());
    }
    Ok(serde_json::from_str(text).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn records_are_listed_searched_and_read_within_their_caps_and_without_secrets() {
    let (address, pool) = serve("crudifier_mcp_reads", "").await;
    let read = call(address, READER, "read_shop_film", json!({ "film_id": 1 }))
        .await
        .unwrap();
    let alien = &read["record"];
    for (name, value) in [
        ("title", json!("Alien")),
        ("rental_rate", json!("2.99")),
        ("rating", json!("R")),
        ("copies", json!(u64::MAX)),
        ("dubbed", json!(true)),
        ("in_stock", json!(true)),
        ("release_year", json!(1979)),
        ("weight", json!(0.1)),
        ("shown_at", json!("20:30:00")),
        ("length", Value::Null),
    ] {
        assert_eq!(alien[name], value, "{name}");
    }
    for (arguments, title) in [
        (json!({ "search": "ali" }), "Alien"),
        (json!({ "search": "0%" }), "100% Wolf"),
        (json!({ "where": { "language_id": 2 } }), "100% Wolf"),
        (json!({ "where": { "rating": "R", "length": null } }), "Alien"),
        (json!({ "where": { "in_stock": false } }), "100% Wolf"),
        (json!({ "where": { "dubbed": true } }), "Alien"),
        (json!({ "where": { "copies": u64::MAX } }), "Alien"),
        (json!({ "where": { "rental_rate": "2.990" } }), "Alien"),
        (json!({ "where": { "weight": 0.1 } }), "Alien"),
        (json!({ "where": { "shown_at": "20:30:00" } }), "Alien"),
        (json!({ "limit": 1, "offset": 1 }), "100% Wolf"),
    ] {
        let list = call(address, READER, "list_shop_film", arguments.clone())
            .await
            .unwrap_or_else(|e| panic!("{arguments}: {e}"));
        assert_eq!(list["records"].as_array().unwrap().len(), 1, "{arguments}");
        assert_eq!(list["records"][0]["record"]["title"], title, "{arguments}");
    }
    let first = call(address, READER, "list_shop_film", json!({ "limit": 1 }))
        .await
        .unwrap();
    assert_eq!(first["next_offset"], 1);
    let shelf = call(address, READER, "read_shop_shelf", json!({ "code": "a-1" }))
        .await
        .unwrap();
    assert_eq!(shelf["record"]["name"], "Drama");

    sqlx::query("update film set description = repeat('é', 20000) where film_id = 1")
        .execute(&pool)
        .await
        .unwrap();
    let read = call(address, READER, "read_shop_film", json!({ "film_id": 1 }))
        .await
        .unwrap();
    assert_eq!(read["record"]["description"].as_str().unwrap().chars().count(), 10_000);
    assert_eq!(read["cut"], json!(["description"]));
    let missing = call(address, READER, "read_shop_film", json!({ "film_id": 9 })).await;
    assert_eq!(missing.unwrap_err(), "there is no record with that key");

    let coupons = call(address, READER, "list_shop_coupon", json!({})).await.unwrap();
    assert_eq!(coupons["records"][0]["record"]["percent"], 10);
    assert!(!coupons.to_string().contains("hidden"), "{coupons}");
    let view = call(address, READER, "list_shop_film_list", json!({ "search": "Alien" }))
        .await
        .unwrap();
    assert_eq!(view["records"][0]["record"]["language"], "English");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_MYSQL_URL"]
async fn records_are_created_edited_and_deleted_checked_and_in_the_audit_log() {
    let (address, pool) = serve("crudifier_mcp_writes", "create,edit,delete").await;
    let film = json!({
        "title": "Heat", "language_id": 1, "rental_rate": "3.50", "rating": "R", "dubbed": true, "in_stock": false,
        "copies": u64::MAX, "score": 0.5,
    });
    let created = call(address, ADMIN, "create_shop_film", film).await.unwrap();
    for (name, value) in [
        ("film_id", json!(3)),
        ("title_length", json!(4)),
        ("dubbed", json!(true)),
        ("in_stock", json!(false)),
        ("copies", json!(u64::MAX)),
        ("score", json!(0.5)),
    ] {
        assert_eq!(created["record"][name], value, "{name}");
    }
    let edited = call(
        address,
        ADMIN,
        "edit_shop_film",
        json!({ "film_id": 3, "title": "Heat'; drop table film; --", "rating": null }),
    )
    .await
    .unwrap();
    assert_eq!(edited["record"]["title"], "Heat'; drop table film; --");
    assert_eq!(edited["record"]["rating"], Value::Null);
    assert_eq!(edited["record"]["rental_rate"], "3.50", "a column not given stays");

    for (tool, wrong, told) in [
        ("create_shop_film", json!({ "language_id": 1 }), "title is missing"),
        (
            "create_shop_film",
            json!({ "title": "X", "language_id": 99 }),
            "foreign key",
        ),
        (
            "create_shop_film",
            json!({ "title": "X", "language_id": 1, "rental_rate": -1 }),
            "film_rate",
        ),
        (
            "create_shop_film",
            json!({ "title": "refused", "language_id": 1 }),
            "the shop refuses this title",
        ),
        (
            "create_shop_film",
            json!({ "title": "x".repeat(200), "language_id": 1 }),
            "too long",
        ),
        (
            "create_shop_film",
            json!({ "title": "X", "language_id": 1, "stars": 999 }),
            "Out of range",
        ),
        (
            "create_shop_film",
            json!({ "title": "X", "language_id": 1, "shown_at": "late" }),
            "Incorrect time",
        ),
        ("create_shop_coupon", json!({ "percent": 5 }), "coupon_id is missing"),
        ("edit_shop_film", json!({ "film_id": 3 }), "no column to change"),
        ("edit_shop_film", json!({ "film_id": 99, "title": "X" }), "no record"),
        ("delete_shop_language", json!({ "language_id": 1 }), "foreign key"),
    ] {
        let refused = call(address, ADMIN, tool, wrong.clone()).await.unwrap_err();
        assert!(refused.contains(told), "{tool} {wrong}: {refused}");
    }
    let note = json!({ "Text": "a", "order": 1, "a`b": "c", "data": { "deep": [1, "two"] } });
    let note = call(address, ADMIN, "create_shop_note", note).await.unwrap();
    assert_eq!(note["record"]["data"], json!({ "deep": [1, "two"] }));
    assert_eq!(note["record"]["a`b"], "c");
    let rental = json!({
        "film_id": 3, "rented_at": "2026-12-31T14:30:00+02:00", "returned_at": "2026-12-31T14:30:00Z",
        "due": "2027-01-02T03:04:05", "day": "2027-01-02",
    });
    let rental = call(address, ADMIN, "create_shop_rental", rental).await.unwrap();
    for (name, value) in [
        ("rented_at", "2026-12-31T12:30:00+00:00"),
        ("returned_at", "2026-12-31T14:30:00+00:00"),
        ("due", "2027-01-02T03:04:05"),
        ("day", "2027-01-02"),
    ] {
        assert_eq!(rental["record"][name], value, "{name}");
    }
    call(address, ADMIN, "delete_shop_rental", json!({ "rental_id": 1 }))
        .await
        .unwrap();
    let pair = json!({ "actor_id": 1, "film_id": 3 });
    call(address, ADMIN, "create_shop_film_actor", pair.clone())
        .await
        .unwrap();
    call(address, ADMIN, "delete_shop_film_actor", pair).await.unwrap();
    let empty = call(address, ADMIN, "create_shop_import_log", json!({})).await;
    assert_eq!(empty.unwrap_err(), "there is no such tool");
    let deleted = call(address, ADMIN, "delete_shop_film", json!({ "film_id": 3 }))
        .await
        .unwrap();
    assert_eq!(deleted, json!({ "deleted": true }));

    let log: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "select changed_by, changed_table, changed_key, action, concat(coalesce(`before`, ''), coalesce(`after`, '')) \
         from bails_audit order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let changes: Vec<(&str, &str, &str)> = log.iter().map(|l| (&*l.1, &*l.2, &*l.3)).collect();
    assert_eq!(
        changes,
        [
            ("film", "3", "insert"),
            ("film", "3", "update"),
            ("\"Note\"", "1", "insert"),
            ("rental", "1", "insert"),
            ("rental", "1", "delete"),
            ("film_actor", "1,3", "insert"),
            ("film_actor", "1,3", "delete"),
            ("film", "3", "delete"),
        ]
    );
    assert!(log.iter().all(|l| l.0 == "mcp:admin"));
    assert!(log[0].4.contains("\"title\":\"Heat\""), "{}", log[0].4);
}
