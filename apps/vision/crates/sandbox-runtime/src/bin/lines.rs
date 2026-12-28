//! 창 없는 앱: 표준 입력 한 줄에 명령 하나, 표준 출력 한 줄에 답 하나. 명령은 화면이 쓰는 것(`rt_call`)과 같습니다.
//!
//!   {"id":1,"cmd":"world_new","args":{"seed":7,"size":64,"profile":"minecraft_like"}}  ->  {"id":1,"ok":true,"result":{…}}
//!   {"id":2,"cmd":"game_play","args":{"ticks":6000,"trace":true}}
//!
//! `GEMMA2_DIR`(embeddinggemma-2 폴더)을 주면 앱처럼 프로그램에 든 배운 눈으로 놉니다. `COLUMN_READER` 는 그 대신 쓸 칸 판독기 파일이고,
//! 그것이 없으면 프로세서에서는 앱처럼 색 규칙으로 놉니다. `RUNTIME_DIR` 은 기록 폴더입니다.
//! 기록은 표준 오류로 나갑니다. `cmd_shutdown` 이나 입력의 끝에서 끝납니다.
use std::io::{BufRead, Write};
use std::path::PathBuf;

use sandbox_runtime::{Runtime, RuntimeConfig};
use serde_json::{json, Value};

fn main() -> anyhow::Result<()> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut rt = Runtime::new(RuntimeConfig::default(), include_str!("../../../../data/world_lexicon.json"), folder("RUNTIME_DIR").as_deref())?;
    let reader = folder("COLUMN_READER");
    if let Some(gemma) = folder("GEMMA2_DIR") {
        let device = lv_core::device::select_device()?;
        rt.battle_senses_on(device.clone());
        if reader.is_none() && device.is_cpu() {
            eprintln!("[PLAY EYES] the colour rules: no graphics card");
        } else {
            let name = reader.as_ref().map_or("the reader inside the program".into(), |reader| reader.display().to_string());
            eprintln!("[PLAY EYES] {name} on {}", lv_core::device::device_label(&device));
            rt.game_eyes_at(gemma, reader, device);
        }
    } else {
        anyhow::ensure!(reader.is_none(), "COLUMN_READER needs GEMMA2_DIR");
    }
    eprintln!("ready");
    for line in std::io::stdin().lock().lines() {
        let ask: Value = serde_json::from_str(&line?)?;
        let cmd = ask["cmd"].as_str().unwrap_or_default();
        let answer = match cmd {
            "cmd_shutdown" => Ok(Value::Null),
            _ => rt.api_call(cmd, &ask["args"]),
        };
        let out = match answer {
            Ok(result) => json!({"id": ask["id"], "ok": true, "result": result}),
            Err(error) => json!({"id": ask["id"], "ok": false, "error": error}),
        };
        println!("{out}");
        std::io::stdout().flush()?;
        if cmd == "cmd_shutdown" {
            break;
        }
    }
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
