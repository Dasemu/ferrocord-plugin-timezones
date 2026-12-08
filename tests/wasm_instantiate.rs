//! Loads the built `.wasm` into wasmi under the documented limits (16 MiB
//! memory, per-hook fuel) with a tiny fake host, and drives real hooks.
//!
//! Build first: `cargo build --release --target wasm32-unknown-unknown`
//! (`build.sh` does). Without the module the test skips, unless
//! `TIMEZONES_EXPECT_WASM=1` (CI) turns that into a failure.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use ferrocord_plugin_sdk::abi::{
    self, CommandInput, DecorateReq, Event, LoadInfo, MessageInfo, SelfUser, SettingValue, TextReq,
    UserInfo, UserLookupReq, UsersResult, hook, op,
};
use wasmi::{
    Caller, Config, Engine, Extern, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
};

const LOAD_FUEL: u64 = 50_000_000;
const EVENT_FUEL: u64 = 50_000_000;
const COMMAND_FUEL: u64 = 100_000_000;
const NOW: u64 = 1_751_332_320_000; // 2025-07-01 01:12 UTC

#[derive(Default)]
struct Host {
    limits: Option<StoreLimits>,
    pending: Vec<u8>,
    kv: HashMap<String, Vec<u8>>,
    decorated: Vec<DecorateReq>,
    toasts: Vec<String>,
    inserts: Vec<String>,
    lookups: Vec<UserLookupReq>,
}

fn wasm_path() -> Option<PathBuf> {
    let name = "timezones.wasm";
    let mut roots = vec![];
    if let Some(t) = std::env::var_os("CARGO_TARGET_DIR") {
        roots.push(PathBuf::from(t));
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target"));
    roots
        .into_iter()
        .map(|r| r.join("wasm32-unknown-unknown/release").join(name))
        .find(|p| p.is_file())
}

fn handle(h: &mut Host, op_id: i32, input: &[u8]) -> Result<Vec<u8>, i32> {
    match op_id {
        op::TOAST => h
            .toasts
            .push(abi::decode::<TextReq>(input).map_err(|_| -2)?.text),
        op::COMPOSER_INSERT => h
            .inserts
            .push(abi::decode::<TextReq>(input).map_err(|_| -2)?.text),
        op::DECORATE => h.decorated.push(abi::decode(input).map_err(|_| -2)?),
        op::NOW_MS => return abi::encode(&NOW).map_err(|_| -2),
        op::KV_GET => {
            let k: abi::KeyReq = abi::decode(input).map_err(|_| -2)?;
            let v =
                h.kv.get(&k.key)
                    .cloned()
                    .map(ferrocord_plugin_sdk::serde_bytes::ByteBuf::from);
            return abi::encode(&v).map_err(|_| -2);
        }
        op::KV_SET => {
            let k: abi::KvSetReq = abi::decode(input).map_err(|_| -2)?;
            h.kv.insert(k.key, k.value);
        }
        op::SELF_USER => {
            return abi::encode(&Some(SelfUser {
                id: 222_222_222_222_222_222,
                name: "Me".into(),
            }))
            .map_err(|_| -2);
        }
        op::LOOKUP_USERS => {
            h.lookups.push(abi::decode(input).map_err(|_| -2)?);
            return abi::encode(&77u64).map_err(|_| -2);
        }
        op::LOG => {}
        _ => return Err(-1), // DENIED: the manifest grants nothing else
    }
    Ok(Vec::new())
}

struct Plugin {
    store: Store<Host>,
    alloc: wasmi::TypedFunc<i32, i32>,
    call: wasmi::TypedFunc<(i32, i32, i32), i64>,
    memory: Memory,
}

impl Plugin {
    fn new(wasm: &[u8]) -> Self {
        let mut c = Config::default();
        c.consume_fuel(true).wasm_multi_memory(false);
        let engine = Engine::new(&c);
        let module = Module::new(&engine, wasm).expect("valid module");
        let mut store = Store::new(&engine, Host::default());
        store.data_mut().limits = Some(
            StoreLimitsBuilder::new()
                .memory_size(16 << 20)
                .memories(1)
                .tables(4)
                .instances(1)
                .build(),
        );
        store.limiter(|h| h.limits.as_mut().unwrap());
        store.set_fuel(LOAD_FUEL).unwrap();
        let mut l = Linker::<Host>::new(&engine);
        l.func_wrap(
            "ferrocord",
            "host_call",
            |mut c: Caller<'_, Host>, o: i32, p: i32, n: i32| -> i32 {
                let mem = c
                    .get_export("memory")
                    .and_then(Extern::into_memory)
                    .unwrap();
                let (data, h) = mem.data_and_store_mut(&mut c);
                let input = data[p as usize..(p + n) as usize].to_vec();
                match handle(h, o, &input) {
                    Ok(out) => {
                        let n = out.len() as i32;
                        h.pending = out;
                        n
                    }
                    Err(code) => code,
                }
            },
        )
        .unwrap();
        l.func_wrap(
            "ferrocord",
            "host_take",
            |mut c: Caller<'_, Host>, p: i32, n: i32| -> i32 {
                let mem = c
                    .get_export("memory")
                    .and_then(Extern::into_memory)
                    .unwrap();
                let (data, h) = mem.data_and_store_mut(&mut c);
                let n = (n as usize).min(h.pending.len());
                data[p as usize..p as usize + n].copy_from_slice(&h.pending[..n]);
                h.pending.clear();
                n as i32
            },
        )
        .unwrap();
        let inst = l
            .instantiate_and_start(&mut store, &module)
            .expect("instantiates");
        let version = inst
            .get_typed_func::<(), i32>(&store, "fc_abi_version")
            .unwrap();
        assert_eq!(version.call(&mut store, ()).unwrap(), 1);
        Plugin {
            alloc: inst.get_typed_func(&store, "fc_alloc").unwrap(),
            call: inst.get_typed_func(&store, "fc_call").unwrap(),
            memory: inst.get_memory(&store, "memory").unwrap(),
            store,
        }
    }

    /// Runs a hook; returns the fuel it used.
    fn hook<T: serde::Serialize>(&mut self, id: i32, input: &T, fuel: u64) -> u64 {
        let bytes = abi::encode(input).unwrap();
        self.store.set_fuel(fuel).unwrap();
        let ptr = self
            .alloc
            .call(&mut self.store, bytes.len() as i32)
            .unwrap();
        self.memory.data_mut(&mut self.store)[ptr as usize..ptr as usize + bytes.len()]
            .copy_from_slice(&bytes);
        let r = self
            .call
            .call(&mut self.store, (id, ptr, bytes.len() as i32))
            .expect("no trap");
        assert_ne!(r, -1, "plugin could not decode the input");
        fuel - self.store.get_fuel().unwrap()
    }
}

#[test]
fn built_module_runs_under_the_documented_limits() {
    let Some(path) = wasm_path() else {
        assert!(
            std::env::var_os("TIMEZONES_EXPECT_WASM").is_none(),
            "timezones.wasm is not built (run build.sh)"
        );
        eprintln!("skipping: timezones.wasm not built");
        return;
    };
    let wasm = std::fs::read(path).unwrap();
    assert!(wasm.len() < 8 << 20, "plugin.wasm cap is 8 MiB");
    let mut p = Plugin::new(&wasm);

    let mut settings = BTreeMap::new();
    settings.insert("clock".to_owned(), SettingValue::Str("24h".into()));
    settings.insert("show_current".to_owned(), SettingValue::Bool(false));
    let used = p.hook(
        hook::LOAD,
        &LoadInfo {
            api_version: 1,
            plugin_id: "timezones".into(),
            settings,
            locale: "en".into(),
            self_user_id: Some(222_222_222_222_222_222),
        },
        LOAD_FUEL,
    );
    assert!(used < LOAD_FUEL / 10, "load used {used}");

    let me = 222_222_222_222_222_222u64;
    let ana = 111_111_111_111_111_111u64;
    let cmd = |args: &str| CommandInput {
        name: "tz".into(),
        args: args.into(),
        channel_id: 1,
        guild_id: None,
    };
    let msg = |id, author, name: &str, mine| MessageInfo {
        id,
        author_id: author,
        author_name: name.into(),
        timestamp_ms: NOW,
        mine,
        ..Default::default()
    };

    // /tz me works before any message, from the id given at load.
    p.hook(hook::COMMAND, &cmd("me Asia/Tokyo"), COMMAND_FUEL);
    assert!(
        p.store.data().toasts.last().unwrap().contains("Asia/Tokyo"),
        "{:?}",
        p.store.data().toasts
    );

    p.hook(
        hook::EVENT,
        &Event::MessageCreate {
            message: msg(1, me, "Me", true),
        },
        EVENT_FUEL,
    );
    // An unseen person is looked up first; the zone is set on the answer.
    let used = p.hook(
        hook::COMMAND,
        &cmd(&format!("set <@{ana}> Europe/Madrid")),
        COMMAND_FUEL,
    );
    assert!(used < COMMAND_FUEL / 10, "command used {used}");
    assert_eq!(p.store.data().lookups[0].user_ids, vec![ana]);
    p.hook(
        hook::USERS,
        &UsersResult {
            request_id: 77,
            guild_id: None,
            users: vec![UserInfo {
                id: ana,
                name: "Ana".into(),
                ..Default::default()
            }],
        },
        COMMAND_FUEL,
    );
    assert!(
        p.store
            .data()
            .toasts
            .last()
            .unwrap()
            .contains("Europe/Madrid")
    );
    assert!(p.store.data().kv.contains_key("zones"));

    // A full history page (50 messages) stays far inside the event budget.
    let messages: Vec<_> = (10..60)
        .map(|i| msg(i, if i % 2 == 0 { ana } else { me }, "Ana", false))
        .collect();
    let used = p.hook(
        hook::EVENT,
        &Event::History {
            channel_id: 1,
            messages,
        },
        EVENT_FUEL,
    );
    // Every message of the page is badged here (both authors have a zone).
    assert!(used < EVENT_FUEL / 5, "history used {used}");
    let d = &p.store.data().decorated;
    let ana_badge = d.iter().rev().find(|r| r.message_id == 58).unwrap();
    assert_eq!(ana_badge.decorations[0].text, "\u{1F552} 03:12");
    let me_badge = d.iter().rev().find(|r| r.message_id == 59).unwrap();
    assert_eq!(me_badge.decorations[0].text, "\u{1F552} 10:12");

    // An edit re-draws the badge from the event's author.
    let before = p.store.data().decorated.len();
    p.hook(
        hook::EVENT,
        &Event::MessageUpdate {
            id: 10,
            channel_id: 1,
            content: Some("edited".into()),
            old_content: None,
            author_id: Some(ana),
            author_name: Some("Ana".into()),
            guild_id: None,
            mine: false,
        },
        EVENT_FUEL,
    );
    assert_eq!(p.store.data().decorated.len(), before + 1);

    let t = CommandInput {
        name: "time".into(),
        args: format!("<@{ana}>"),
        channel_id: 1,
        guild_id: None,
    };
    p.hook(hook::COMMAND, &t, COMMAND_FUEL);
    assert_eq!(p.store.data().inserts.last().unwrap(), "It's 03:12 for Ana");

    // Survives a restart: a fresh instance with the same store sees the zone.
    let kv = p.store.data().kv.clone();
    let mut q = Plugin::new(&wasm);
    q.store.data_mut().kv = kv;
    q.hook(
        hook::LOAD,
        &LoadInfo {
            api_version: 1,
            ..Default::default()
        },
        LOAD_FUEL,
    );
    q.hook(
        hook::EVENT,
        &Event::MessageCreate {
            message: msg(99, ana, "Ana", false),
        },
        EVENT_FUEL,
    );
    assert_eq!(q.store.data().decorated.len(), 1);
}
