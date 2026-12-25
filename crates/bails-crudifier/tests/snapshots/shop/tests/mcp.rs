//! The MCP server of the application bails-crudifier wrote for the shop (#979), over HTTP on a new database of the
//! PostgreSQL server `BAILS_CRUDIFIER_PG_URL` names: a request without a role's token is refused; the tools are those
//! the role's rights and the writes allowed give, and never show a secret; records are listed, searched, read, created,
//! edited and deleted, with their values checked and capped, and every write in the audit log.
//!
//! Not written by the generator: the snapshot's test, kept next to what it tests.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};

use serde_json::{Value, json};
use shop_admin::access::Rights;
use shop_admin::{audit, connect, mcp};
use sqlx::postgres::PgPool;
use sqlx::{AssertSqlSafe, Executor};

const ADMIN: &str = "admin-0123456789abcdef0123456789abcdef";
const READER: &str = "reader-0123456789abcdef0123456789abcdef";

fn rights() -> Rights {
    Rights::new(include_str!("../admin.toml"), "").unwrap()
}

/// The server on the shop, in a new database `name`, whose agents may make `writes`.
async fn serve(name: &str, writes: &str) -> (SocketAddr, PgPool) {
    let url = std::env::var("BAILS_CRUDIFIER_PG_URL").expect("BAILS_CRUDIFIER_PG_URL names a PostgreSQL server");
    let admin = connect(&url).unwrap();
    admin
        .execute(AssertSqlSafe(format!("drop database if exists {name} with (force)")))
        .await
        .unwrap();
    admin.execute(AssertSqlSafe(format!("create database {name}"))).await.unwrap();
    admin.close().await;
    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let pool = connect(&format!("{server}/{name}")).unwrap();
    sqlx::raw_sql(include_str!("../../../fixtures/shop.sql"))
        .execute(&pool)
        .await
        .expect("the shop is created");
    sqlx::raw_sql(
        "insert into language (name) values ('English'), ('Spanish');
         insert into film (title, language_id, rental_rate, rating) values ('Alien', 1, 2.99, 'R'), ('100% Wolf', 2, 1, 'PG');
         insert into sales.coupon values ('0a1b2c3d-0000-4000-8000-000000000001', 10, 'hidden');",
    )
    .execute(&pool)
    .await
    .unwrap();
    audit::create(&pool).await.unwrap();
    let rights = rights();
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

async fn tools(address: SocketAddr, token: &str) -> Vec<String> {
    let answer = ask(address, token, "tools/list", json!({})).await;
    let tools = answer["result"]["tools"].as_array().unwrap();
    tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn only_a_role_s_token_is_answered() {
    let (address, _pool) = serve("crudifier_mcp_tokens", "").await;
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string();
    for headers in ["", "Authorization: Bearer wrong\r\n", "Authorization: Basic YTpi\r\n"] {
        assert_eq!(
            post(address, headers.to_owned(), ping.clone()).await.0,
            401,
            "{headers}"
        );
    }
    let bearer = format!("Authorization: Bearer {READER}\r\n");
    assert_eq!(post(address, bearer.clone(), ping.clone()).await.0, 200);
    let other_site = format!("{bearer}Origin: https://example.org\r\n");
    assert_eq!(post(address, other_site, ping.clone()).await.0, 403);
    let same_site = format!("{bearer}Origin: http://{address}\r\n");
    assert_eq!(post(address, same_site, ping).await.0, 200);
    assert_eq!(post(address, bearer.clone(), "{".to_owned()).await.0, 400);
    assert_eq!(post(address, bearer.clone(), " ".repeat(300 * 1024)).await.0, 413);
    let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string();
    assert_eq!(post(address, bearer, notification).await.0, 202);

    let answer = ask(
        address,
        READER,
        "initialize",
        json!({ "protocolVersion": "2025-06-18" }),
    )
    .await;
    assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answer["result"]["serverInfo"]["name"], "shop-admin");
    assert_eq!(
        ask(address, READER, "nothing", json!({})).await["error"]["code"],
        -32601
    );
}

#[test]
fn tokens_and_writes_are_checked_as_they_are_read() {
    let rights = rights();
    for wrong in [
        "admin".to_owned(),
        "admin:short".to_owned(),
        format!("nobody:{ADMIN}"),
        format!("admin:{ADMIN},reader:{ADMIN}"),
    ] {
        let Err(error) = mcp::Tokens::new(&wrong, &rights) else {
            panic!("{wrong} is taken")
        };
        assert!(!error.contains(ADMIN), "{error}");
    }
    assert!(mcp::writes("read").is_err());
    assert_eq!(mcp::writes("create, delete").unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn the_tools_are_those_of_the_role_s_rights_and_of_the_writes_allowed() {
    let (address, _pool) = serve("crudifier_mcp_rights", "").await;
    let names = tools(address, ADMIN).await;
    assert!(names.contains(&"list_public_film".to_owned()), "{names:?}");
    assert!(names.contains(&"read_sales_note".to_owned()), "{names:?}");
    assert!(names.contains(&"list_public_film_list".to_owned()), "{names:?}");
    assert!(
        !names.contains(&"read_public_film_list".to_owned()),
        "a view has no key"
    );
    assert!(
        names
            .iter()
            .all(|name| name.starts_with("list_") || name.starts_with("read_")),
        "{names:?}"
    );
    let refused = call(address, ADMIN, "delete_public_film", json!({ "film_id": 1 })).await;
    assert_eq!(refused.unwrap_err(), "there is no such tool");

    let (address, _pool) = serve("crudifier_mcp_rights_writes", "create,edit").await;
    let names = tools(address, ADMIN).await;
    assert!(names.contains(&"create_public_film".to_owned()), "{names:?}");
    assert!(names.contains(&"edit_public_film".to_owned()), "{names:?}");
    assert!(names.contains(&"edit_sales_badge".to_owned()), "{names:?}");
    assert!(
        !names.contains(&"create_sales_badge".to_owned()),
        "its photograph is required, and no tool writes it"
    );
    assert!(!names.iter().any(|name| name.starts_with("delete_")), "{names:?}");
    let names = tools(address, READER).await;
    assert!(!names.iter().any(|name| name.starts_with("create_")), "{names:?}");
    let refused = call(address, READER, "create_public_language", json!({ "name": "French" })).await;
    assert_eq!(refused.unwrap_err(), "there is no such tool");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn records_are_listed_searched_and_read_within_their_caps_and_without_secrets() {
    let (address, pool) = serve("crudifier_mcp_reads", "").await;
    let list = call(address, READER, "list_public_film", json!({})).await.unwrap();
    assert_eq!(list["records"].as_array().unwrap().len(), 2);
    let alien = &list["records"][0]["record"];
    assert_eq!(alien["title"], "Alien");
    assert_eq!(alien["rental_rate"], "2.99");
    assert_eq!(alien["rating"], "R");

    for (arguments, title) in [
        (json!({ "search": "ali" }), "Alien"),
        (json!({ "search": "0%" }), "100% Wolf"),
        (json!({ "where": { "language_id": 2 } }), "100% Wolf"),
        (json!({ "where": { "rating": "R", "length": null } }), "Alien"),
        (json!({ "limit": 1, "offset": 1 }), "100% Wolf"),
    ] {
        let list = call(address, READER, "list_public_film", arguments.clone())
            .await
            .unwrap();
        assert_eq!(list["records"].as_array().unwrap().len(), 1, "{arguments}");
        assert_eq!(list["records"][0]["record"]["title"], title, "{arguments}");
    }
    let first = call(address, READER, "list_public_film", json!({ "limit": 1 }))
        .await
        .unwrap();
    assert_eq!(first["next_offset"], 1);
    for wrong in [
        json!({ "limit": 101 }),
        json!({ "limit": -1 }),
        json!({ "search": "a".repeat(201) }),
        json!({ "where": { "nothing": 1 } }),
        json!({ "order": "title" }),
    ] {
        assert!(
            call(address, READER, "list_public_film", wrong.clone()).await.is_err(),
            "{wrong}"
        );
    }

    sqlx::query("update film set description = repeat('é', 20000) where film_id = 1")
        .execute(&pool)
        .await
        .unwrap();
    let read = call(address, READER, "read_public_film", json!({ "film_id": 1 }))
        .await
        .unwrap();
    assert_eq!(read["record"]["description"].as_str().unwrap().chars().count(), 10_000);
    assert_eq!(read["cut"], json!(["description"]));
    let missing = call(address, READER, "read_public_film", json!({ "film_id": 9 })).await;
    assert_eq!(missing.unwrap_err(), "there is no record with that key");

    let coupons = call(address, READER, "list_sales_coupon", json!({})).await.unwrap();
    assert_eq!(coupons["records"][0]["record"]["percent"], 10);
    assert!(!coupons.to_string().contains("hidden"), "{coupons}");
    let asked = call(
        address,
        READER,
        "list_sales_coupon",
        json!({ "where": { "access_token": "hidden" } }),
    )
    .await;
    assert!(asked.is_err());
    let described = ask(address, ADMIN, "tools/list", json!({})).await.to_string();
    assert!(!described.contains("access_token"));
    let view = call(address, READER, "list_public_film_list", json!({ "search": "Alien" }))
        .await
        .unwrap();
    assert_eq!(view["records"][0]["record"]["language"], "English");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs BAILS_CRUDIFIER_PG_URL"]
async fn records_are_created_edited_and_deleted_checked_and_in_the_audit_log() {
    let (address, pool) = serve("crudifier_mcp_writes", "create,edit,delete").await;
    let film = json!({ "title": "Heat", "language_id": 1, "rental_rate": "3.50", "rating": "R" });
    let created = call(address, ADMIN, "create_public_film", film).await.unwrap();
    assert_eq!(created["record"]["film_id"], 3);
    assert_eq!(created["record"]["title_length"], 4);
    let edited = call(
        address,
        ADMIN,
        "edit_public_film",
        json!({ "film_id": 3, "title": "Heat'; drop table film; --", "rating": null }),
    )
    .await
    .unwrap();
    assert_eq!(edited["record"]["title"], "Heat'; drop table film; --");
    assert_eq!(edited["record"]["rating"], Value::Null);
    assert_eq!(edited["record"]["rental_rate"], "3.50", "a column not given stays");

    for (tool, wrong) in [
        ("create_public_film", json!({ "language_id": 1 })),
        ("create_public_film", json!({ "title": " ", "language_id": 1 })),
        ("create_public_film", json!({ "title": "X", "language_id": 99 })),
        (
            "create_public_film",
            json!({ "title": "X", "language_id": 1, "rating": "XXX" }),
        ),
        (
            "create_public_film",
            json!({ "title": "X", "language_id": 1, "rental_rate": -1 }),
        ),
        (
            "create_public_film",
            json!({ "title": "X", "language_id": 1, "film_id": 7 }),
        ),
        (
            "create_public_film",
            json!({ "title": "x".repeat(10_001), "language_id": 1 }),
        ),
        ("edit_public_film", json!({ "film_id": 3 })),
        ("edit_public_film", json!({ "film_id": 3, "title": null })),
        ("edit_public_film", json!({ "film_id": 99, "title": "X" })),
        (
            "edit_sales_coupon",
            json!({ "coupon_id": "0a1b2c3d-0000-4000-8000-000000000001", "access_token": "x" }),
        ),
        ("delete_public_language", json!({ "language_id": 1 })),
        ("delete_public_film", json!({ "film_id": 99 })),
    ] {
        assert!(
            call(address, ADMIN, tool, wrong.clone()).await.is_err(),
            "{tool} {wrong}"
        );
    }
    let note = json!({ "Text": "a", "order": 1, "data": { "deep": [1, "two"] } });
    let note = call(address, ADMIN, "create_sales_note", note).await.unwrap();
    assert_eq!(note["record"]["data"], json!({ "deep": [1, "two"] }));
    let pair = json!({ "percent": 5, "coupon_id": "0a1b2c3d-0000-4000-8000-000000000002" });
    call(address, ADMIN, "create_sales_coupon", pair).await.unwrap();
    let coupon = json!({ "coupon_id": "0a1b2c3d-0000-4000-8000-000000000001" });
    call(address, ADMIN, "delete_sales_coupon", coupon).await.unwrap();
    let deleted = call(address, ADMIN, "delete_public_film", json!({ "film_id": 3 }))
        .await
        .unwrap();
    assert_eq!(deleted, json!({ "deleted": true }));

    let log: Vec<(String, String, String, String)> = sqlx::query_as(
        "select changed_by, changed_table, action, coalesce(before, '') || coalesce(after, '') from bails_audit order by id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let changes: Vec<(&str, &str, &str)> = log.iter().map(|l| (&*l.0, &*l.1, &*l.2)).collect();
    assert_eq!(
        changes,
        [
            ("mcp:admin", "film", "insert"),
            ("mcp:admin", "film", "update"),
            ("mcp:admin", "\"Note\"", "insert"),
            ("mcp:admin", "coupon", "insert"),
            ("mcp:admin", "coupon", "delete"),
            ("mcp:admin", "film", "delete"),
        ]
    );
    assert!(log[0].3.contains("\"title\": \"Heat\""), "{}", log[0].3);
    assert!(!log.iter().any(|l| l.3.contains("hidden")), "no secret is logged");
}
