#[path = "picker.rs"] mod picker;
#[path = "discord.rs"] mod discord;
#[path = "open_url.rs"] mod open_url;
#[path = "secure_store.rs"] mod secure_store;

use reqwest::{blocking::Client, Url};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use sha1::Digest as _;
use serde_json::{json, Value};
use std::{fs, io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream, ToSocketAddrs}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, sync::{Arc, Mutex}, thread, time::{Duration, SystemTime, UNIX_EPOCH}};

const MAX_DOWNLOAD: u64 = 250 * 1024 * 1024;
struct State { root: PathBuf, child: Option<Child>, started_at: Option<std::time::Instant>, last_exit_code: Option<i32>, launch_count: u64, crash_count: u64, logs: String, browse_path: String, files_active: bool, discord: discord::Session }
fn client() -> Result<Client, String> { Client::builder().user_agent("HavenMinecraftControl/0.2.3 (https://arena.ai)").timeout(Duration::from_secs(90)).build().map_err(|e|e.to_string()) }
fn response(mut s: TcpStream, status: &str, typ: &str, body: &str) { let _=write!(s,"HTTP/1.1 {}\r\nContent-Type: {}; charset=utf-8\r\nAccess-Control-Allow-Origin: http://127.0.0.1:4173\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",status,typ,body.as_bytes().len(),body); }
fn json_escape(x:&str)->String { x.replace('\\',"\\\\").replace('"',"\\\"").replace('\n',"\\n").replace('\r',"") }
fn json_reply(status:&'static str,v:Value)->(&'static str,String) { (status, v.to_string()) }
fn query(path:&str,key:&str)->String { let q=path.split_once('?').map(|x|x.1).unwrap_or(""); for pair in q.split('&') { let mut p=pair.splitn(2,'='); if p.next()==Some(key){return decode(p.next().unwrap_or(""));}} String::new() }
fn decode(s:&str)->String { let b=s.as_bytes();let mut o=Vec::new();let mut i=0;while i<b.len(){if b[i]==b'%'&&i+2<b.len(){if let Ok(v)=u8::from_str_radix(&s[i+1..i+3],16){o.push(v);i+=3;continue}}o.push(if b[i]==b'+'{b' '}else{b[i]});i+=1;}String::from_utf8_lossy(&o).into_owned() }
fn enc(s:&str)->String { let mut o=String::new();for b in s.bytes(){if b.is_ascii_alphanumeric()||b"-_.~".contains(&b){o.push(b as char)}else{o.push_str(&format!("%{:02X}",b));}} o }
fn get_json(url:&str,key:Option<&str>)->Result<Value,String>{let c=client()?;let mut r=c.get(url);if let Some(k)=key{r=r.header("x-api-key",k);}let r=r.send().map_err(|e|e.to_string())?;let status=r.status();let t=r.text().map_err(|e|e.to_string())?;if !status.is_success(){return Err(format!("Upstream returned {}: {}",status,t.chars().take(300).collect::<String>()));}serde_json::from_str(&t).map_err(|e|format!("Invalid upstream JSON: {}",e))}
fn safe_name(name:&str)->Result<String,String>{let p=Path::new(name);let n=p.file_name().and_then(|v|v.to_str()).unwrap_or("");if n.is_empty()||n=="."||n==".."||n.contains('/')||n.contains('\\'){return Err("Unsafe filename from provider".into());}Ok(n.to_string())}
fn save_remote(url:&str,dest:&Path,allowed:&[&str])->Result<u64,String>{
    use std::io::{Seek,SeekFrom};
    const CHUNK:u64=4*1024*1024;
    const WORKERS:usize=4;
    let check_host=|u:&Url|->Result<(),String>{let host=u.host_str().unwrap_or("");if u.scheme()!="https"||!allowed.iter().any(|d|host==*d||host.ends_with(&format!(".{}",d))){return Err(format!("Download host is not allowed: {}",host));}Ok(())};
    let u=Url::parse(url).map_err(|e|e.to_string())?;check_host(&u)?;
    let c=client()?;
    if let Some(p)=dest.parent(){fs::create_dir_all(p).map_err(|e|e.to_string())?;}
    let part=dest.with_extension("haven-part");
    let _=fs::remove_file(&part);
    // Prefer four HTTP byte-range workers, but fall back safely for CDNs without Range support.
    let ranged=(||->Result<u64,String>{
        let head=c.head(u.clone()).send().map_err(|e|e.to_string())?;
        check_host(head.url())?;
        let total=head.content_length().ok_or("No Content-Length; use regular download")?;
        if total==0||total>MAX_DOWNLOAD||!head.headers().get(reqwest::header::ACCEPT_RANGES).and_then(|v|v.to_str().ok()).map(|v|v.to_ascii_lowercase().contains("bytes")).unwrap_or(false){return Err("Server does not advertise byte ranges; use regular download".into());}
        let final_url=head.url().clone();
        let chunks:Vec<(u64,u64)>= (0..total).step_by(CHUNK as usize).map(|start|(start,(start+CHUNK-1).min(total-1))).collect();
        let file=fs::File::create(&part).map_err(|e|e.to_string())?;file.set_len(total).map_err(|e|e.to_string())?;
        let file=Arc::new(Mutex::new(file));
        for batch in chunks.chunks(WORKERS){
            let results=thread::scope(|scope|{
                let mut tasks=Vec::new();
                for &(start,end) in batch{
                    let client=c.clone();let target=final_url.clone();let file=Arc::clone(&file);
                    tasks.push(scope.spawn(move||->Result<(),String>{
                        let mut res=client.get(target).header(reqwest::header::RANGE,format!("bytes={start}-{end}")).send().map_err(|e|e.to_string())?;
                        if res.status()!=reqwest::StatusCode::PARTIAL_CONTENT{return Err(format!("Range request returned {} instead of 206",res.status()));}
                        let expected=(end-start+1) as usize;
                        let content_range=res.headers().get(reqwest::header::CONTENT_RANGE).and_then(|v|v.to_str().ok()).unwrap_or("");
                        if !content_range.starts_with(&format!("bytes {start}-{end}/{total}")){return Err(format!("Unexpected Content-Range: {content_range}"));}
                        let bytes=res.bytes().map_err(|e|e.to_string())?;
                        if bytes.len()!=expected{return Err(format!("Range length mismatch: expected {expected}, got {}",bytes.len()));}
                        let mut f=file.lock().map_err(|_|"Download file lock poisoned".to_string())?;
                        f.seek(SeekFrom::Start(start)).map_err(|e|e.to_string())?;
                        f.write_all(&bytes).map_err(|e|e.to_string())?;Ok(())
                    }));
                }
                for task in tasks{match task.join(){Ok(Ok(()))=>{},Ok(Err(e))=>return Err(e),Err(_)=>return Err("Range worker panicked".into())}}
                Ok::<(),String>(())
            });
            results?;
        }
        Ok(total)
    })();
    if let Ok(size)=ranged{fs::rename(&part,dest).map_err(|e|e.to_string())?;return Ok(size);}
    let _=fs::remove_file(&part);
    // Robust single-stream fallback: bounded disk streaming, not whole-file RAM buffering.
    let mut r=c.get(u).send().map_err(|e|e.to_string())?;
    check_host(r.url())?;
    if !r.status().is_success(){return Err(format!("Download failed: {}",r.status()));}
    if r.content_length().unwrap_or(0)>MAX_DOWNLOAD{return Err("File exceeds 250 MB limit".into());}
    let mut f=fs::File::create(&part).map_err(|e|e.to_string())?;
    let copied=std::io::copy(&mut r.take(MAX_DOWNLOAD+1),&mut f).map_err(|e|e.to_string())?;
    if copied>MAX_DOWNLOAD{let _=fs::remove_file(&part);return Err("File exceeds 250 MB limit".into());}
    f.flush().map_err(|e|e.to_string())?;
    fs::rename(&part,dest).map_err(|e|e.to_string())?;
    Ok(copied)
}
fn engine_catalog(engine:&str)->Result<Value,String>{match engine{"vanilla"=>{let m=get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",None)?;let arr=m["versions"].as_array().ok_or("No versions")?;Ok(json!({"latest":m["latest"],"versions":arr.iter().filter(|v|v["type"]=="release").map(|v|json!({"id":v["id"],"type":v["type"],"url":v["url"]})).collect::<Vec<_>>()}))},"paper"=>{let v=get_json("https://fill.papermc.io/v3/projects/paper",None)?;let mut all=vec![];if let Some(groups)=v["versions"].as_object(){for versions in groups.values(){if let Some(a)=versions.as_array(){for ver in a{if let Some(x)=ver.as_str(){all.push(json!(x));}}}}}Ok(json!({"versions":all}))},"purpur"=>{let v=get_json("https://api.purpurmc.org/v2/purpur",None)?;Ok(json!({"versions":v["versions"].as_array().cloned().unwrap_or_default()}))},"fabric"=>{let v=get_json("https://meta.fabricmc.net/v2/versions/game",None)?;Ok(json!({"versions":v.as_array().unwrap_or(&vec![]).iter().filter(|x|x["stable"].as_bool().unwrap_or(false)).map(|x|x["version"].clone()).collect::<Vec<_>>()}))},_=>Err("Unknown server core".into())}}
fn install_core(root:&Path,b:&Value)->Result<Value,String>{let engine=b["engine"].as_str().unwrap_or("");let version=b["version"].as_str().unwrap_or("");if version.is_empty(){return Err("Choose a Minecraft version".into());}let dest=root.join("server.jar");if dest.exists()&&!b["replace"].as_bool().unwrap_or(false){return Err("server.jar already exists. Confirm replacement in the app first.".into());}let url=match engine{"vanilla"=>{let m=get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",None)?;let item=m["versions"].as_array().ok_or("Version list empty")?.iter().find(|v|v["id"].as_str()==Some(version)).ok_or("Version not found in Mojang manifest")?;let meta=get_json(item["url"].as_str().ok_or("Missing version metadata URL")?,None)?;meta["downloads"]["server"]["url"].as_str().ok_or("This Minecraft version has no server jar")?.to_string()},"paper"=>{let v=get_json(&format!("https://fill.papermc.io/v3/projects/paper/versions/{}/builds",enc(version)),None)?;let builds=v.as_array().ok_or("No Paper builds for this version")?;let b=builds.iter().find(|b|b["channel"].as_str()==Some("STABLE")).ok_or("No stable Paper build for this version")?;b["downloads"]["server:default"]["url"].as_str().ok_or("Paper did not supply a server download")?.to_string()},"purpur"=>format!("https://api.purpurmc.org/v2/purpur/{}/latest/download",enc(version)),"fabric"=>{let loaders=get_json(&format!("https://meta.fabricmc.net/v2/versions/loader/{}",enc(version)),None)?;let loader=loaders.as_array().and_then(|a|a.iter().find(|x|x["loader"]["stable"].as_bool().unwrap_or(false))).and_then(|x|x["loader"]["version"].as_str()).ok_or("No stable Fabric loader found")?;let installers=get_json("https://meta.fabricmc.net/v2/versions/installer",None)?;let inst=installers.as_array().and_then(|a|a.iter().find(|x|x["stable"].as_bool().unwrap_or(false))).and_then(|x|x["version"].as_str()).ok_or("No stable Fabric installer found")?;format!("https://meta.fabricmc.net/v2/versions/loader/{}/{}/{}/server/jar",enc(version),enc(loader),enc(inst))},_=>return Err("Unknown server core".into())};let size=save_remote(&url,&dest,&["mojang.com","minecraft.net","papermc.io","fill-data.papermc.io","purpurmc.org","fabricmc.net"])?;let metadata_dir=root.join(".haven");if fs::create_dir_all(&metadata_dir).is_ok(){let _=fs::write(metadata_dir.join("server.json"),json!({"engine":engine,"minecraft_version":version}).to_string());}Ok(json!({"ok":true,"engine":engine,"version":version,"filename":"server.jar","size":size}))}
fn install_custom_core(root:&Path,b:&Value)->Result<Value,String>{
    let raw=b["path"].as_str().unwrap_or("").trim();
    if raw.is_empty(){return Err("Укажи полный путь к своему .jar файлу.".into());}
    let source=PathBuf::from(raw).canonicalize().map_err(|e|format!("Не удалось открыть файл ядра: {e}"))?;
    if source.extension().and_then(|x|x.to_str()).map(|x|!x.eq_ignore_ascii_case("jar")).unwrap_or(true){return Err("Можно выбрать только файл .jar".into());}
    let meta=fs::metadata(&source).map_err(|e|e.to_string())?;
    if !meta.is_file(){return Err("Выбранный путь не является файлом.".into());}
    if meta.len()==0||meta.len()>MAX_DOWNLOAD{return Err("Размер ядра должен быть от 1 байта до 250 МБ.".into());}
    let dest=root.join("server.jar");
    if source==dest.canonicalize().unwrap_or_default(){return Err("Выбранный файл уже является активным server.jar.".into());}
    fs::create_dir_all(root).map_err(|e|e.to_string())?;
    if dest.exists(){
        let backups=root.join("backups");fs::create_dir_all(&backups).map_err(|e|e.to_string())?;
        let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        fs::copy(&dest,backups.join(format!("server-jar-before-custom-{stamp}.jar"))).map_err(|e|format!("Не удалось сохранить резервную копию текущего ядра: {e}"))?;
    }
    fs::copy(&source,&dest).map_err(|e|format!("Не удалось скопировать выбранное ядро: {e}"))?;
    Ok(json!({"ok":true,"filename":source.file_name().unwrap_or_default().to_string_lossy(),"size":meta.len(),"target":"server.jar"}))
}
fn load_launch_config(root:&Path)->Value {
    let path=root.join(".haven").join("launch.json");
    fs::read_to_string(path).ok().and_then(|s|serde_json::from_str::<Value>(&s).ok()).unwrap_or_else(||json!({"java_path":"","xms_mb":1024,"xmx_mb":4096}))
}
fn save_launch_config(root:&Path,value:&Value)->Result<Value,String>{
    let java_path=value["java_path"].as_str().unwrap_or("").trim();
    let xms=value["xms_mb"].as_u64().ok_or("Начальная память должна быть целым числом МБ.")?;
    let xmx=value["xmx_mb"].as_u64().ok_or("Максимальная память должна быть целым числом МБ.")?;
    if xms<128||xmx<128||xms>262144||xmx>262144||xms>xmx{return Err("Память должна быть 128–262144 МБ; Xms не может превышать Xmx.".into());}
    let clean=json!({"java_path":java_path,"xms_mb":xms,"xmx_mb":xmx});
    let dir=root.join(".haven");fs::create_dir_all(&dir).map_err(|e|format!("Не удалось создать .haven: {e}"))?;
    fs::write(dir.join("launch.json"),serde_json::to_vec_pretty(&clean).map_err(|e|e.to_string())?).map_err(|e|format!("Не удалось сохранить параметры запуска: {e}"))?;
    Ok(clean)
}
fn shell_single_quote(s:&str)->String { format!("'{}'",s.replace("'", "'\\''")) }
fn generate_start_scripts(root:&Path)->Result<Value,String>{
    let jar=resolve_server_jar(root)?;let jar_name=jar.file_name().and_then(|n|n.to_str()).ok_or("Имя JAR не является UTF-8")?;
    let cfg=load_launch_config(root);let xms=cfg["xms_mb"].as_u64().unwrap_or(1024);let xmx=cfg["xmx_mb"].as_u64().unwrap_or(4096);
    let bat_name=jar_name.replace('%',"%%");
    let bat=format!(
        "@echo off\r\n\
         setlocal\r\n\
         cd /d \"%~dp0\"\r\n\
         set \"JAVA_EXE=java\"\r\n\
         if exist \"%~dp0runtimes\\java\\bin\\java.exe\" set \"JAVA_EXE=%~dp0runtimes\\java\\bin\\java.exe\"\r\n\
         echo Starting Minecraft server...\r\n\
         \"%JAVA_EXE%\" -Xms{xms}M -Xmx{xmx}M -jar \"{bat_name}\" nogui\r\n\
         set \"EXIT_CODE=%ERRORLEVEL%\"\r\n\
         echo.\r\n\
         echo Server stopped with exit code %EXIT_CODE%.\r\n\
         pause\r\n\
         exit /b %EXIT_CODE%\r\n",
    );
    let quoted=shell_single_quote(jar_name);
    let sh=format!("#!/usr/bin/env bash\nset -u\ncd \"$(dirname \"$0\")\" || exit 1\nJAVA_BIN=java\nif [ -x \"$PWD/runtimes/java/bin/java\" ]; then JAVA_BIN=\"$PWD/runtimes/java/bin/java\"; fi\nexec \"$JAVA_BIN\" -Xms{xms}M -Xmx{xmx}M -jar {quoted} nogui\n");
    let bat_path=root.join("start.bat");let sh_path=root.join("start.sh");
    for p in [&bat_path,&sh_path]{if p.exists(){return Err(format!("{} уже существует — Haven не будет его перезаписывать.",p.file_name().unwrap_or_default().to_string_lossy()));}}
    fs::write(&bat_path,bat.as_bytes()).map_err(|e|format!("Не удалось создать start.bat: {e}"))?;
    if let Err(e)=fs::write(&sh_path,sh.as_bytes()){let _=fs::remove_file(&bat_path);return Err(format!("Не удалось создать start.sh: {e}"));}
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt;fs::set_permissions(&sh_path,fs::Permissions::from_mode(0o755)).map_err(|e|format!("Скрипты созданы, но не удалось сделать start.sh исполняемым: {e}"))?; }
    Ok(json!({"ok":true,"files":["start.bat","start.sh"],"jar":jar_name,"xms_mb":xms,"xmx_mb":xmx}))
}
fn server_properties_map(root:&Path)->std::collections::HashMap<String,String>{
    let mut map=std::collections::HashMap::new();
    if let Ok(text)=fs::read_to_string(root.join("server.properties")){for line in text.lines(){let line=line.trim();if line.is_empty()||line.starts_with('#'){continue}if let Some((k,v))=line.split_once('='){map.insert(k.trim().to_string(),v.trim().to_string());}}}
    map
}
fn server_endpoint(root:&Path)->(String,u16){let p=server_properties_map(root);let host=p.get("server-ip").filter(|s|!s.is_empty()).map(String::as_str).unwrap_or("127.0.0.1");let port=p.get("server-port").and_then(|s|s.parse().ok()).unwrap_or(25565);(host.to_string(),port)}
fn server_is_listening(root:&Path)->bool{let (host,port)=server_endpoint(root);TcpStream::connect_timeout(&format!("{host}:{port}").to_socket_addrs().ok().and_then(|mut a|a.next()).unwrap_or_else(||std::net::SocketAddr::from(([127,0,0,1],port))),Duration::from_millis(350)).is_ok()}
fn rcon_read_packet(stream:&mut TcpStream)->Result<(i32,i32,Vec<u8>),String>{let mut len=[0u8;4];stream.read_exact(&mut len).map_err(|e|format!("Не удалось прочитать ответ RCON: {e}"))?;let len=i32::from_le_bytes(len);if !(10..=65536).contains(&len){return Err("RCON вернул некорректный пакет".into())}let mut data=vec![0u8;len as usize];stream.read_exact(&mut data).map_err(|e|format!("RCON ответ оборвался: {e}"))?;let id=i32::from_le_bytes(data[0..4].try_into().unwrap());let kind=i32::from_le_bytes(data[4..8].try_into().unwrap());Ok((id,kind,data[8..data.len().saturating_sub(2)].to_vec()))}
fn rcon_write_packet(stream:&mut TcpStream,id:i32,kind:i32,payload:&str)->Result<(),String>{let mut body=Vec::new();body.extend_from_slice(&id.to_le_bytes());body.extend_from_slice(&kind.to_le_bytes());body.extend_from_slice(payload.as_bytes());body.extend_from_slice(&[0,0]);stream.write_all(&(body.len() as i32).to_le_bytes()).and_then(|_|stream.write_all(&body)).map_err(|e|format!("Не удалось отправить RCON-команду: {e}"))}
fn rcon_execute(root:&Path,command:&str)->Result<String,String>{
    let p=server_properties_map(root);
    if p.get("enable-rcon").map(|v|v.eq_ignore_ascii_case("true"))!=Some(true){return Err("Для управления отдельным сервером включи enable-rcon=true в server.properties.".into())}
    let password=p.get("rcon.password").filter(|v|!v.is_empty()).ok_or_else(||"RCON включён, но rcon.password пуст.".to_string())?;
    let port=p.get("rcon.port").and_then(|s|s.parse::<u16>().ok()).unwrap_or(25575);
    let (host,_)=server_endpoint(root);let addr=format!("{host}:{port}").to_socket_addrs().map_err(|e|format!("Не удалось определить RCON-адрес: {e}"))?.next().ok_or("Не удалось определить RCON-адрес")?;
    let mut stream=TcpStream::connect_timeout(&addr,Duration::from_secs(2)).map_err(|e|format!("Не удалось подключиться к RCON {addr}: {e}"))?;stream.set_read_timeout(Some(Duration::from_secs(3))).ok();stream.set_write_timeout(Some(Duration::from_secs(3))).ok();
    rcon_write_packet(&mut stream,1,3,password)?;let (id,_,_)=rcon_read_packet(&mut stream)?;if id != 1{return Err("RCON отклонил пароль или вернул неожиданный ответ. Проверь rcon.password локально.".into())}
    rcon_write_packet(&mut stream,2,2,command)?;let (id,_,text)=rcon_read_packet(&mut stream)?;if id!=2{return Err("RCON вернул ответ на другую команду.".into())}Ok(String::from_utf8_lossy(&text).trim().to_string())
}
fn rcon_stop_server(root:&Path)->Result<(),String>{rcon_execute(root,"stop").map(|_|())}
fn parse_spark_tps(logs:&str)->Option<Value>{
    for line in logs.lines().rev(){let lower=line.to_ascii_lowercase();let Some(pos)=lower.find("tps from last") else{continue};let Some((_,tail))=line[pos..].split_once(':') else{continue};let values:Vec<f64>=tail.split(|c:char|!(c.is_ascii_digit()||c=='.'||c=='-')).filter(|s|!s.is_empty()).filter_map(|s|s.parse().ok()).collect();if values.len()>=3{return Some(json!({"available":true,"tps_1m":values[0],"tps_5m":values[1],"tps_15m":values[2],"raw":line.trim(),"source":"spark"}));}}
    None
}
fn spark_details(root:&Path)->Result<Value,String>{
    let server=server_folder_info(root,"",false);let core=server["core"].as_str().unwrap_or("");let version=server["minecraft_version"].as_str().unwrap_or("");
    let platform=match core{"Paper"|"Purpur"=>"paper","Spigot"=>"bukkit","Fabric"=>"fabric","Forge"=>"forge","NeoForge"=>"neoforge",_=>return Err(format!("Spark не поддерживает автоматически определённое ядро «{}». Выбери Paper/Purpur, Spigot, Fabric, Forge или NeoForge.",if core.is_empty(){"не определено"}else{core}))};
    let parts:Vec<u32>=version.split('.').filter_map(|p|p.parse().ok()).collect();let paper_builtin=platform=="paper"&&parts.len()>=2&&(parts[0]>1||(parts[0]==1&&parts[1]>=21));
    let dir=if platform=="paper"||platform=="bukkit"{root.join("plugins")}else{root.join("mods")};
    let existing=fs::read_dir(&dir).ok().into_iter().flatten().flatten().find(|e|e.path().is_file()&&e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("spark")&&e.path().extension().and_then(|x|x.to_str()).map(|x|x.eq_ignore_ascii_case("jar")).unwrap_or(false)).map(|e|e.file_name().to_string_lossy().to_string());
    let installed=paper_builtin||existing.is_some();
    Ok(json!({"supported":true,"core":core,"minecraft_version":version,"platform":platform,"target_dir":if platform=="paper"||platform=="bukkit"{"plugins"}else{"mods"},"built_in":paper_builtin,"installed":installed,"file":existing,"requires_restart":!installed,"source":"https://spark.lucko.me/download","license":"GPL-3.0"}))
}
fn install_spark(root:&Path)->Result<Value,String>{
    let info=spark_details(root)?;if info["built_in"].as_bool()==Some(true){return Ok(json!({"ok":true,"built_in":true,"restart_required":false,"message":"В Paper 1.21+ Spark уже встроен; ничего скачивать не нужно."}))}if info["installed"].as_bool()==Some(true){return Ok(json!({"ok":true,"already_installed":true,"restart_required":false,"file":info["file"]}))}
    let meta=get_json("https://sparkapi.lucko.me/download",None)?;let platform=info["platform"].as_str().unwrap_or("");let asset=meta.get(platform).ok_or_else(||format!("Официальный каталог Spark пока не публикует сборку для {platform}."))?;
    let name=safe_name(asset["fileName"].as_str().ok_or("В каталоге Spark нет имени JAR")?)?;let url=asset["url"].as_str().ok_or("В каталоге Spark нет ссылки на JAR")?;let expected=asset["sha1"].as_str().ok_or("В каталоге Spark нет SHA-1 контрольной суммы")?.to_ascii_lowercase();
    if expected.len()!=40||!expected.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Официальный каталог вернул некорректную SHA-1 сумму.".into())}
    let dir=root.join(info["target_dir"].as_str().unwrap_or("plugins"));fs::create_dir_all(&dir).map_err(|e|format!("Не удалось подготовить папку установки Spark: {e}"))?;let dest=dir.join(name);
    if dest.exists(){return Err(format!("Файл {} уже существует; Haven не будет перезаписывать его.",dest.file_name().unwrap_or_default().to_string_lossy()))}
    let bytes=save_remote(url,&dest,&["lucko.me"])?;let data=fs::read(&dest).map_err(|e|e.to_string())?;let actual=format!("{:x}",sha1::Sha1::digest(&data));if actual!=expected{let _=fs::remove_file(&dest);return Err("SHA-1 загруженного Spark JAR не совпал с официальным каталогом; файл удалён.".into())}
    Ok(json!({"ok":true,"file":dest.file_name().unwrap_or_default().to_string_lossy(),"bytes":bytes,"target_dir":info["target_dir"],"restart_required":true,"message":"Spark загружен с официального каталога и проверен по SHA-1. Перезапусти сервер, чтобы активировать его."}))
}
fn poll_server_process(state:&mut State)->bool {
    let child_status=state.child.as_mut().and_then(|c|c.try_wait().ok()).flatten();
    let running=state.child.is_some()&&child_status.is_none();
    if let Some(status)=child_status {
        state.child=None;state.started_at=None;state.last_exit_code=status.code();
        if status.success(){state.logs.push_str("\n[manager] Server process exited successfully.\n");}
        else{state.crash_count+=1;state.logs.push_str(&format!("\n[crash] Server process exited with code {:?}. Check the Minecraft console output above.\n",status.code()));}
    }
    running
}
fn dispatch(method:&str,path:&str,body:&str,root:&Path)->Option<(&'static str,String)>{let route=path.split('?').next().unwrap_or(path);let result:Result<Value,String>=match (method,route){("GET","/api/pick-folder")=>picker::pick_server_folder(root),("GET","/api/pick-jar")=>picker::pick_server_jar(),("GET","/api/pick-java")=>picker::pick_java_executable(),("GET","/api/launch/config")=>Ok(load_launch_config(root)),("POST","/api/launch/config")=>serde_json::from_str::<Value>(body).map_err(|e|e.to_string()).and_then(|v|save_launch_config(root,&v)),("POST","/api/launch/scripts")=>generate_start_scripts(root),("GET","/api/files/read")=>read_server_file(root,&query(path,"path")),("POST","/api/files/create")=>file_operation(root,body,"create"),("POST","/api/files/rename")=>file_operation(root,body,"rename"),("POST","/api/files/delete")=>file_operation(root,body,"delete"),("POST","/api/files/copy-move")=>copy_move_entry(root,body),("POST","/api/files/open")=>serde_json::from_str::<Value>(body).map_err(|e|e.to_string()).and_then(|v|open_url::open_file(root,v["path"].as_str().unwrap_or("")).map(|_|json!({"ok":true}))), ("POST","/api/files/write")=>serde_json::from_str::<Value>(body).map_err(|e|e.to_string()).and_then(|v|write_server_file(root,v["path"].as_str().unwrap_or(""),v["content"].as_str().unwrap_or("")).map(|_|json!({"ok":true}))),("GET","/api/monitor/spark")=>spark_details(root),("GET","/api/engines/catalog")=>engine_catalog(&query(path,"engine")),("POST","/api/engines/install")=>serde_json::from_str::<Value>(body).map_err(|e|e.to_string()).and_then(|v|install_core(root,&v)),("POST","/api/engines/custom")=>serde_json::from_str::<Value>(body).map_err(|e|e.to_string()).and_then(|v|install_custom_core(root,&v)),_=>return None};Some(match result{Ok(v)=>json_reply("200 OK",v),Err(e)=>json_reply("400 Bad Request",json!({"error":e}))})}
fn copy_dir(src:&Path,dst:&Path)->std::io::Result<()>{fs::create_dir_all(dst)?;for e in fs::read_dir(src)?{let e=e?;let d=dst.join(e.file_name());if e.file_type()?.is_dir(){copy_dir(&e.path(),&d)?;}else{fs::copy(e.path(),d)?;}}Ok(())}
fn count_jars(dir:&Path)->usize{fs::read_dir(dir).ok().into_iter().flatten().flatten().filter(|e|e.path().is_file()&&e.path().extension().and_then(|x|x.to_str()).map(|x|x.eq_ignore_ascii_case("jar")).unwrap_or(false)).count()}
fn server_folder_info(root:&Path,logs:&str,running:bool)->Value{
    let props=fs::read_to_string(root.join("server.properties")).unwrap_or_default();let mut map=std::collections::HashMap::new();for line in props.lines(){if let Some((k,v))=line.split_once('='){map.insert(k.trim(),v.trim());}}
    let jar=resolve_server_jar(root).ok();let jar_name=jar.as_ref().and_then(|p|p.file_name()).map(|n|n.to_string_lossy().to_string()).unwrap_or_default();let low=jar_name.to_ascii_lowercase();let all_logs=fs::read_to_string(root.join("logs/latest.log")).unwrap_or_default();let log_lower=all_logs.to_ascii_lowercase();
    let core_guess=if low.contains("paper"){"Paper"}else if low.contains("purpur"){"Purpur"}else if low.contains("fabric"){"Fabric"}else if low.contains("neoforge"){"NeoForge"}else if low.contains("forge"){"Forge"}else if low.contains("folia"){"Folia"}else if low.contains("spigot"){"Spigot"}else if low.contains("server")||low.contains("vanilla"){"Vanilla"}else if log_lower.contains("this server is running paper version"){"Paper"}else if log_lower.contains("this server is running purpur version"){"Purpur"}else if log_lower.contains("loading minecraft")&&log_lower.contains("fabric loader"){"Fabric"}else if log_lower.contains("neoforge")&&log_lower.contains("modloading"){"NeoForge"}else if log_lower.contains("forge mod loading")||log_lower.contains("modlauncher"){"Forge"}else if !jar_name.is_empty(){"Custom JAR"}else{"Ядро не найдено"};
    let engine_meta=fs::read_to_string(root.join(".haven/server.json")).ok().and_then(|v|serde_json::from_str::<Value>(&v).ok()).unwrap_or_default();let core=match engine_meta["engine"].as_str().unwrap_or(""){"paper"=>"Paper","purpur"=>"Purpur","fabric"=>"Fabric","forge"=>"Forge","neoforge"=>"NeoForge","vanilla"=>"Vanilla",_=>core_guess};
    let mut mc_version=engine_meta["minecraft_version"].as_str().unwrap_or("").to_string();
    if mc_version.is_empty(){
        for line in all_logs.lines().chain(logs.lines()) {
            let l=line.to_ascii_lowercase();
            for key in ["starting minecraft server version ","minecraft version "] {
                if let Some(i)=l.find(key){
                    let v=line[i+key.len()..].split_whitespace().next().unwrap_or("").trim_matches(|c:char|!c.is_ascii_alphanumeric()&&c!='.'&&c!='-');
                    if !v.is_empty(){mc_version=v.to_string();break}
                }
            }
            if !mc_version.is_empty(){break}
        }
    }
    if mc_version.is_empty(){let parts:Vec<&str>=jar_name.trim_end_matches(".jar").split('-').collect();mc_version=parts.iter().find(|p|p.chars().next().map(|c|c.is_ascii_digit()).unwrap_or(false)&&p.contains('.')).copied().unwrap_or("").to_string();}
    let mut worlds=Vec::new();if let Ok(entries)=fs::read_dir(root){for entry in entries.flatten(){if entry.path().is_dir()&&entry.path().join("level.dat").is_file(){worlds.push(entry.file_name().to_string_lossy().to_string());}}}worlds.sort();let world_count=worlds.len();
    let mods=count_jars(&root.join("mods"));let plugins=count_jars(&root.join("plugins"));
    let mut online=std::collections::HashSet::new();let mut seen_players=false;for line in all_logs.lines().chain(logs.lines()){for (suffix,joined) in [(" joined the game",true),(" left the game",false)]{if let Some((before,_))=line.split_once(suffix){let name=before.split_whitespace().last().unwrap_or("").trim_matches(|c:char|!c.is_ascii_alphanumeric()&&c!='_'&&c!='-');if !name.is_empty(){seen_players=true;if joined{online.insert(name.to_string());}else{online.remove(name);}}}}}
    let backups=root.join("backups");let latest=fs::read_dir(&backups).ok().into_iter().flatten().flatten().filter_map(|e|{let m=e.metadata().ok()?;Some((m.modified().ok()?,e.file_name().to_string_lossy().to_string()))}).max_by_key(|x|x.0).map(|(t,n)|json!({"name":n,"unix":t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}));
    let root_file_count=fs::read_dir(root).ok().into_iter().flatten().flatten().filter(|e|e.path().is_file()).count();let root_bytes=fs::read_dir(root).ok().into_iter().flatten().flatten().filter_map(|e|e.metadata().ok()).filter(|m|m.is_file()).map(|m|m.len()).sum::<u64>();
    let tps_warning=all_logs.lines().chain(logs.lines()).rev().find(|l|l.to_ascii_lowercase().contains("can't keep up")||l.to_ascii_lowercase().contains("low tps")).map(str::to_string);
    let launch=load_launch_config(root);
    json!({"core":core,"jar":jar_name,"minecraft_version":mc_version,"motd":map.get("motd").copied().unwrap_or(""),"max_players":map.get("max-players").and_then(|x|x.parse::<u32>().ok()),"server_port":map.get("server-port").and_then(|x|x.parse::<u16>().ok()),"world_name":map.get("level-name").copied().unwrap_or("world"),"worlds":worlds,"world_count":world_count,"mods":mods,"plugins":plugins,"players_online":if running&&seen_players{Some(online.len())}else{None},"latest_backup":latest,"root_file_count":root_file_count,"root_file_bytes":root_bytes,"java_path":launch["java_path"].as_str().filter(|s|!s.is_empty()).unwrap_or("Java из PATH"),"xms_mb":launch["xms_mb"].as_u64().unwrap_or(1024),"xmx_mb":launch["xmx_mb"].as_u64().unwrap_or(4096),"eula_accepted":fs::read_to_string(root.join("eula.txt")).map(|s|s.lines().any(|l|l.trim().eq_ignore_ascii_case("eula=true"))).unwrap_or(false),"tps_warning":tps_warning})
}
fn validate_console_command(input:&str)->Result<String,String>{let command=input.trim();if command.is_empty()||command.len()>4096||command.contains('\r')||command.contains('\n')||command.contains('\0'){return Err("Команда должна быть непустой однострочной строкой не длиннее 4096 байт.".into())}Ok(command.to_string())}
fn handle(mut stream:TcpStream,st:Arc<Mutex<State>>){let mut buf=Vec::with_capacity(16384);let mut chunk=[0u8;8192];let mut expected=None;loop{let n=match stream.read(&mut chunk){Ok(0)=>break,Ok(n)=>n,Err(_)=>return};buf.extend_from_slice(&chunk[..n]);if expected.is_none(){if let Some(h)=buf.windows(4).position(|w|w==b"\r\n\r\n"){let header=String::from_utf8_lossy(&buf[..h]);let len=header.lines().find_map(|l|l.split_once(':').filter(|(k,_)|k.eq_ignore_ascii_case("content-length")).and_then(|(_,v)|v.trim().parse::<usize>().ok())).unwrap_or(0);if len>8*1024*1024+4096{response(stream,"413 Payload Too Large","application/json","{\"error\":\"Request too large\"}");return}expected=Some(h+4+len);}}if expected.map(|n|buf.len()>=n).unwrap_or(false){break}if buf.len()>8*1024*1024+16384{return}}let req=String::from_utf8_lossy(&buf);let (head,body)=req.split_once("\r\n\r\n").unwrap_or((&req,""));let line=head.lines().next().unwrap_or("");let mut p=line.split_whitespace();let method=p.next().unwrap_or("GET");let path=p.next().unwrap_or("/");if method=="OPTIONS"{response(stream,"204 No Content","text/plain","");return}let route=path.split('?').next().unwrap_or(path);if method=="GET"&&route=="/api/app/installer-status"{let mut state=st.lock().unwrap();let server_running=poll_server_process(&mut state)||server_is_listening(&state.root);response(stream,"200 OK","application/json",&json!({"server_running":server_running}).to_string());return}if method=="GET"&&route=="/api/app/settings"{let state=st.lock().unwrap();response(stream,"200 OK","application/json",&json!({"server_root":state.root.display().to_string()}).to_string());return}if method=="GET"&&route=="/api/app/pick-folder"{let initial=st.lock().unwrap().root.clone();match picker::pick_server_folder(&initial){Ok(result)=>{if let Some(raw)=result["path"].as_str(){let selected=PathBuf::from(raw);let mut state=st.lock().unwrap();if poll_server_process(&mut state)||server_is_listening(&state.root){response(stream,"409 Conflict","application/json","{\"error\":\"Сначала останови Minecraft-сервер, затем меняй рабочую папку.\"}");return}if !selected.is_dir(){response(stream,"400 Bad Request","application/json","{\"error\":\"Выбранная папка не существует.\"}");return}if let Err(error)=persist_server_root(&selected){response(stream,"500 Internal Server Error","application/json",&json!({"error":error}).to_string());return}state.root=selected.clone();state.logs.push_str(&format!("\n[manager] Server folder changed to {}.\n",selected.display()));response(stream,"200 OK","application/json",&json!({"server_root":selected.display().to_string(),"cancelled":false}).to_string());return}response(stream,"200 OK","application/json",&result.to_string())},Err(error)=>response(stream,"400 Bad Request","application/json",&json!({"error":error}).to_string())}return}if method=="POST"&&route=="/api/app/quit"{response(stream,"200 OK","application/json","{\"ok\":true}");thread::spawn(||{thread::sleep(Duration::from_millis(250));std::process::exit(0)});return}if method=="GET"&&route=="/api/host/hello"{let v=json!({"protocol":"haven-host/v1","protocol_major":1,"app_version":env!("CARGO_PKG_VERSION"),"host_pid":std::process::id(),"bind":"127.0.0.1","transport":"loopback-http","auth_required":true,"remote_access":false});response(stream,"200 OK","application/json",&v.to_string());return}if method=="GET"&&route=="/api/discord/status"{let mut state=st.lock().unwrap();if state.discord.authorized&&discord::should_refresh(&state.discord){if let Err(error)=discord::restore_or_refresh(&mut state.discord){state.discord.authorized=false;state.discord.message=Some(format!("Discord-сессия требует входа: {error}"));}}let mut status=discord::status(&state.discord);status["app_version"]=json!(env!("CARGO_PKG_VERSION"));response(stream,"200 OK","application/json",&status.to_string());return}if method=="POST"&&route=="/api/discord/logout"{let mut state=st.lock().unwrap();let _=discord::logout(&mut state.discord);response(stream,"200 OK","application/json","{\"ok\":true}");return}if method=="GET"&&route=="/api/discord/start"{let mut state=st.lock().unwrap();match discord::begin(&mut state.discord){Ok(url)=>response(stream,"200 OK","application/json",&json!({"url":url}).to_string()),Err(e)=>response(stream,"500 Internal Server Error","application/json",&json!({"error":e}).to_string())}return}if method=="GET"&&route=="/oauth/callback"{let code=query(path,"code");let state_value=query(path,"state");let issuer=query(path,"iss");let error=query(path,"error");let mut state=st.lock().unwrap();let result=discord::finish(&mut state.discord,&code,&state_value,&issuer,&error);match result{Ok(_)=>response(stream,"200 OK","text/html","<!doctype html><meta charset=utf-8><title>Haven</title><body style=font:16px sans-serif;background:#111;color:white;padding:40px><h2>Discord подтверждён</h2><p>Вернись в Haven: для доступа потребуется второй фактор и разрешение владельца.</p></body>"),Err(e)=>{state.discord.message=Some(e.clone());state.logs.push_str(&format!("\\n[discord] OAuth failed: {e}\\n"));response(stream,"403 Forbidden","text/html","<!doctype html><meta charset=utf-8><title>Haven</title><body style=font:16px sans-serif;background:#111;color:white;padding:40px><h2>Не удалось войти в Haven</h2><p>Закрой вкладку и вернись в приложение для подробностей.</p></body>")}}return}let authorized=st.lock().unwrap().discord.authorized;if route.starts_with("/api/")&&!authorized{response(stream,"401 Unauthorized","application/json","{\"error\":\"Войди через Discord и получи требуемую роль.\"}");return}let root=st.lock().unwrap().root.clone();if method=="POST"&&route=="/api/monitor/spark/install"{let mut state=st.lock().unwrap();let running=poll_server_process(&mut state)||server_is_listening(&state.root);if running{response(stream,"409 Conflict","application/json","{\"error\":\"Останови сервер перед установкой Spark. После загрузки потребуется перезапуск.\"}");return}match install_spark(&state.root){Ok(v)=>response(stream,"200 OK","application/json",&v.to_string()),Err(e)=>response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string())}return}if method=="GET"&&route=="/api/monitor/tps"{let state=st.lock().unwrap();let data=parse_spark_tps(&state.logs);response(stream,"200 OK","application/json",&data.unwrap_or_else(||json!({"available":false,"message":"TPS появится после запроса Spark на работающем сервере."})).to_string());return}if method=="POST"&&route=="/api/monitor/tps/query"{let mut state=st.lock().unwrap();let running=poll_server_process(&mut state)||server_is_listening(&state.root);if !running{response(stream,"409 Conflict","application/json","{\"error\":\"Сначала запусти сервер.\"}");return}let info=match spark_details(&state.root){Ok(v)=>v,Err(e)=>{response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string());return}};if info["installed"].as_bool()!=Some(true){response(stream,"409 Conflict","application/json","{\"error\":\"Spark не установлен. Установи Spark и перезапусти сервер.\"}");return}let result=if let Some(child)=state.child.as_mut(){if let Some(input)=child.stdin.as_mut(){input.write_all(b"spark tps\n").map_err(|e|e.to_string())}else{Err("Нет stdin у процесса сервера".into())}}else{rcon_execute(&state.root,"spark tps").map(|out|{state.logs.push_str(&format!("\n[MC] [spark] {out}\n"));()})};match result{Ok(())=>{response(stream,"200 OK","application/json","{\"ok\":true}")},Err(e)=>response(stream,"409 Conflict","application/json",&json!({"error":format!("Не удалось запросить TPS. Для внешнего сервера нужен включённый RCON: {e}")}).to_string())}return}if let Some((status,body))=dispatch(method,path,body,&root){response(stream,&status,"application/json",&body);return}let mut x=st.lock().unwrap();let route=path.split('?').next().unwrap_or(path);match (method,route){("GET","/")=>response(stream,"200 OK","text/plain","Haven Host is running. Use the native Haven Client."),("GET","/api/status")=>{let managed_running=poll_server_process(&mut x);let running=managed_running||server_is_listening(&x.root);let uptime_seconds=if running{x.started_at.map(|t|t.elapsed().as_secs()).unwrap_or(0)}else{0};let props=fs::read_to_string(x.root.join("server.properties")).unwrap_or_default();let v=json!({"running":running,"uptime_seconds":uptime_seconds,"last_exit_code":x.last_exit_code,"launch_count":x.launch_count,"crash_count":x.crash_count,"root":x.root.to_string_lossy(),"logs":x.logs,"properties":props,"server":server_folder_info(&x.root,&x.logs,running),"app_version":env!("CARGO_PKG_VERSION")});response(stream,"200 OK","application/json",&v.to_string());},("POST","/api/setup")=>{if let Ok(v)=serde_json::from_str::<Value>(body){if let Some(r)=v["root"].as_str(){let q=PathBuf::from(r);if let Err(e)=fs::create_dir_all(&q).map_err(|e|e.to_string()).and_then(|_|persist_server_root(&q)){response(stream,"500 Internal Server Error","application/json",&json!({"error":e}).to_string());return}x.root=q;}}response(stream,"200 OK","application/json","{\"ok\":true}");},("POST","/api/start")=>{if poll_server_process(&mut x)||server_is_listening(&x.root){response(stream,"409 Conflict","application/json","{\"error\":\"Сервер уже работает под управлением Haven.\"}");return}let jar=match resolve_server_jar(&x.root){Ok(j)=>j,Err(e)=>{response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string());return}};let eula=x.root.join("eula.txt");let accepted=fs::read_to_string(&eula).map(|v|v.lines().any(|l|l.trim().eq_ignore_ascii_case("eula=true"))).unwrap_or(false);if !accepted{response(stream,"400 Bad Request","application/json","{\"error\":\"EULA is not accepted. Review EULA, and create eula.txt with eula=true only if you agree.\"}");return}let jar_name=jar.file_name().unwrap_or_default().to_string_lossy().to_string();let launch=load_launch_config(&x.root);let executable=launch["java_path"].as_str().filter(|s|!s.trim().is_empty()).map(PathBuf::from).unwrap_or_else(||PathBuf::from("java"));let xms=launch["xms_mb"].as_u64().unwrap_or(1024);let xmx=launch["xmx_mb"].as_u64().unwrap_or(4096);let mut java=Command::new(executable);java.arg(format!("-Xms{xms}M")).arg(format!("-Xmx{xmx}M")).args(["-jar"]).arg(&jar_name).arg("nogui").current_dir(&x.root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());#[cfg(windows)]{use std::os::windows::process::CommandExt;java.creation_flags(0x08000000);}match java.spawn(){Ok(mut c)=>{let out=c.stdout.take();let err=c.stderr.take();if let Some(out)=out{collect_child_output(out,st.clone(),"MC");}if let Some(err)=err{collect_child_output(err,st.clone(),"MC");}x.child=Some(c);x.started_at=Some(std::time::Instant::now());x.last_exit_code=None;x.launch_count+=1;x.logs.push_str(&format!("\n[manager] Started {jar_name}; Minecraft console output is connected.\n"));response(stream,"200 OK","application/json","{\"ok\":true}");},Err(e)=>response(stream,"500 Internal Server Error","application/json",&json!({"error":format!("Не удалось запустить Java: {e}")}).to_string())}},("POST","/api/stop")=>{if let Some(mut c)=x.child.take(){if let Some(mut i)=c.stdin.take(){let _=i.write_all(b"stop\n");}let deadline=std::time::Instant::now()+Duration::from_secs(12);let exit_status=loop{match c.try_wait(){Ok(Some(status))=>break Some(status),Ok(None) if std::time::Instant::now()<deadline=>thread::sleep(Duration::from_millis(200)),_=>{let _=c.kill();break c.wait().ok()}}};x.started_at=None;x.last_exit_code=exit_status.and_then(|s|s.code());x.logs.push_str("\n[manager] Server stop requested; process ended.\n");}else if server_is_listening(&x.root){match rcon_stop_server(&x.root){Ok(())=>{x.logs.push_str("\n[manager] Stop sent to externally started server through RCON.\n");let (host,port)=server_endpoint(&x.root);let addr=format!("{host}:{port}").to_socket_addrs().ok().and_then(|mut a|a.next());if let Some(addr)=addr{let deadline=std::time::Instant::now()+Duration::from_secs(15);while std::time::Instant::now()<deadline&&TcpStream::connect_timeout(&addr,Duration::from_millis(250)).is_ok(){thread::sleep(Duration::from_millis(250));}}},Err(e)=>{response(stream,"409 Conflict","application/json",&json!({"error":e}).to_string());return}}}response(stream,"200 OK","application/json","{\"ok\":true}");},("POST","/api/command")=>{let raw=serde_json::from_str::<Value>(body).ok().and_then(|v|v["command"].as_str().map(str::to_string)).unwrap_or_default();let cmd=match validate_console_command(&raw){Ok(command)=>command,Err(error)=>{response(stream,"400 Bad Request","application/json",&json!({"error":error}).to_string());return}};poll_server_process(&mut x);let result=if let Some(child)=x.child.as_mut(){match child.stdin.as_mut(){Some(input)=>writeln!(input,"{}",cmd).map_err(|e|format!("Не удалось отправить команду: {e}")),None=>Err("У процесса сервера недоступен stdin.".into())}}else if server_is_listening(&x.root){match rcon_execute(&x.root,&cmd){Ok(output)=>{if !output.is_empty(){x.logs.push_str(&format!("\n[MC/RCON] {output}\n"));}Ok(())},Err(error)=>Err(error)}}else{Err("Сервер не запущен.".into())};match result{Ok(())=>{x.logs.push_str(&format!("\n> {}\n",cmd));response(stream,"200 OK","application/json","{\"ok\":true}");},Err(error)=>response(stream,"400 Bad Request","application/json",&json!({"error":error}).to_string())}},("POST","/api/properties")=>{let data=serde_json::from_str::<Value>(body).ok().and_then(|v|v["content"].as_str().map(str::to_string)).unwrap_or_default();let _=fs::write(x.root.join("server.properties"),data);response(stream,"200 OK","application/json","{\"ok\":true}");},("POST","/api/backup")=>{let dir=x.root.join("backups");let _=fs::create_dir_all(&dir);let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();let target=dir.join(format!("backup-{}",stamp));let _=fs::create_dir_all(&target);for name in ["world","world_nether","world_the_end","server.properties","eula.txt"]{let src=x.root.join(name);if src.is_dir(){let _=copy_dir(&src,&target.join(name));}else if src.exists(){let _=fs::copy(src,target.join(name));}}x.logs.push_str("\n[manager] Backup created.\n");response(stream,"200 OK","application/json","{\"ok\":true}");},("POST","/api/files/browse")=>{let v=serde_json::from_str::<Value>(body).unwrap_or_default();let rel=v["path"].as_str().unwrap_or("").to_string();match browse_files(&x.root,&rel){Ok(_)=>{x.browse_path=rel;x.files_active=v["active"].as_bool().unwrap_or(true);response(stream,"200 OK","application/json","{\"ok\":true}");},Err(e)=>response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string())}},("POST","/api/files/drop")=>{if !x.files_active{response(stream,"400 Bad Request","application/json","{\"error\":\"Open Files & Worlds before dropping files into Haven.\"}");return}let paths=serde_json::from_str::<Value>(body).ok().and_then(|v|v["paths"].as_array().cloned()).unwrap_or_default().into_iter().filter_map(|v|v.as_str().map(str::to_string)).collect::<Vec<_>>();match copy_dropped_files(&x.root,&x.browse_path,&paths){Ok(v)=>{let drop_target=x.browse_path.clone();x.logs.push_str(&format!("\n[manager] Dropped {} file(s) into {}.\n",paths.len(),drop_target));response(stream,"200 OK","application/json",&v.to_string());},Err(e)=>{x.logs.push_str(&format!("\n[manager] File drop failed: {e}\n"));response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string())}}},("GET","/api/files")=>match browse_files(&x.root,&query(path,"path")){Ok(v)=>response(stream,"200 OK","application/json",&v.to_string()),Err(e)=>response(stream,"400 Bad Request","application/json",&json!({"error":e}).to_string())},_=>response(stream,"404 Not Found","application/json","{\"error\":\"not found\"}")}}

fn settings_file() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Haven").join("settings.json"))
}
fn persist_server_root(root: &Path) -> Result<(), String> {
    if let Some(path) = settings_file() {
        if let Some(parent) = path.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        fs::write(path, serde_json::to_vec_pretty(&json!({"server_root":root.to_string_lossy()})).map_err(|e|e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn saved_server_root() -> Option<PathBuf> {
    let path = settings_file()?;
    let value: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    value["server_root"].as_str().map(PathBuf::from)
}
fn resolve_server_jar(root:&Path)->Result<PathBuf,String>{
    let canonical=root.canonicalize().map_err(|e|format!("Рабочая папка не найдена: {e}"))?;
    let preferred=canonical.join("server.jar");if preferred.is_file(){return Ok(preferred);}
    let mut jars:Vec<PathBuf>=fs::read_dir(&canonical).map_err(|e|e.to_string())?.flatten().map(|e|e.path()).filter(|p|p.is_file()&&p.extension().and_then(|x|x.to_str()).map(|x|x.eq_ignore_ascii_case("jar")).unwrap_or(false)).collect();
    if jars.is_empty(){return Err("В выбранной папке не найдено ядро .jar. Укажи папку с Paper/Vanilla server-файлом или установи ядро во вкладке «Ядро и версии».".into());}
    let rank=|p:&Path|{let n=p.file_name().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();if n.starts_with("paper-")||n.starts_with("purpur-")||n.starts_with("folia-")||n.starts_with("spigot-")||n.starts_with("craftbukkit-")||n.starts_with("server-")||n.starts_with("fabric-server")||n.starts_with("forge-")||n.starts_with("neoforge-")||n.starts_with("arclight-"){0}else{1}};
    jars.sort_by(|a,b|rank(a).cmp(&rank(b)).then_with(||b.metadata().and_then(|m|m.modified()).ok().cmp(&a.metadata().and_then(|m|m.modified()).ok())));
    Ok(jars.remove(0))
}
fn collect_child_output<R:Read+Send+'static>(reader:R,state:Arc<Mutex<State>>,label:&'static str){
    thread::spawn(move||{for line in BufReader::new(reader).lines().map_while(Result::ok){if let Ok(mut s)=state.lock(){s.logs.push_str(&format!("[{label}] {line}\n"));if s.logs.len()>500_000{let cut=s.logs.len()-400_000;s.logs.drain(..cut);}}}});
}
fn safe_leaf_name(name:&str)->Result<&str,String>{
    let p=Path::new(name);if name.trim().is_empty()||p.components().count()!=1||p.file_name().and_then(|x|x.to_str())!=Some(name)||name=="."||name==".."||name.contains('/')||name.contains('\\')||name.contains('\0'){return Err("Имя должно быть одним именем файла или папки без пути.".into());}Ok(name)
}
fn safe_existing_entry(root:&Path,relative:&str)->Result<PathBuf,String>{
    let base=root.canonicalize().map_err(|e|e.to_string())?;let raw=base.join(relative);let meta=fs::symlink_metadata(&raw).map_err(|e|format!("Элемент не найден: {e}"))?;
    if meta.file_type().is_symlink(){return Err("Операции с символическими ссылками отключены для безопасности.".into());}
    let target=raw.canonicalize().map_err(|e|e.to_string())?;if target==base||!target.starts_with(&base){return Err("Нельзя изменять корневую папку сервера или путь вне неё.".into());}Ok(raw)
}
fn safe_parent_and_name(root:&Path,relative_parent:&str,name:&str)->Result<(PathBuf,String),String>{
    let name=safe_leaf_name(name)?.to_string();let base=root.canonicalize().map_err(|e|e.to_string())?;
    let parent=if relative_parent.is_empty(){base.clone()}else{base.join(relative_parent).canonicalize().map_err(|e|e.to_string())?};
    if !parent.starts_with(&base)||!parent.is_dir(){return Err("Родительская папка вне рабочей папки или недоступна.".into());}Ok((parent,name))
}
fn copy_entry_without_links(src:&Path,dst:&Path)->Result<(),String>{
    let meta=fs::symlink_metadata(src).map_err(|e|e.to_string())?;if meta.file_type().is_symlink(){return Err(format!("Символическая ссылка запрещена: {}",src.display()));}
    if meta.is_dir(){fs::create_dir(dst).map_err(|e|e.to_string())?;for item in fs::read_dir(src).map_err(|e|e.to_string())?{let item=item.map_err(|e|e.to_string())?;copy_entry_without_links(&item.path(),&dst.join(item.file_name()))?;}}
    else if meta.is_file(){let mut input=fs::File::open(src).map_err(|e|e.to_string())?;let mut output=fs::OpenOptions::new().write(true).create_new(true).open(dst).map_err(|e|e.to_string())?;std::io::copy(&mut input,&mut output).map_err(|e|e.to_string())?;output.flush().map_err(|e|e.to_string())?;}
    else{return Err("Поддерживаются только обычные файлы и папки.".into());}Ok(())
}
fn copy_move_entry(root:&Path,body:&str)->Result<Value,String>{
    let v:Value=serde_json::from_str(body).map_err(|e|e.to_string())?;let rel=v["path"].as_str().unwrap_or("");let source=safe_existing_entry(root,rel)?;let mode=v["mode"].as_str().unwrap_or("");
    let base=root.canonicalize().map_err(|e|e.to_string())?;let dest_rel=v["destination"].as_str().unwrap_or("");let dest_dir=if dest_rel.is_empty(){base.clone()}else{base.join(dest_rel).canonicalize().map_err(|e|e.to_string())?};
    if !dest_dir.starts_with(&base)||!dest_dir.is_dir(){return Err("Папка назначения должна находиться внутри рабочей папки сервера.".into());}
    if source.is_dir()&&dest_dir.starts_with(&source){return Err("Нельзя копировать или перемещать папку внутрь самой себя.".into());}
    let name=source.file_name().ok_or("Не удалось определить имя элемента")?;let dest=dest_dir.join(name);if dest.exists(){return Err("В папке назначения уже есть элемент с таким именем.".into());}
    match mode{"move"=>fs::rename(&source,&dest).map_err(|e|format!("Перемещение не выполнено: {e}"))?,"copy"=>{if let Err(e)=copy_entry_without_links(&source,&dest){if dest.is_dir(){let _=fs::remove_dir_all(&dest);}else{let _=fs::remove_file(&dest);}return Err(format!("Копирование не выполнено: {e}"));}},_=>return Err("Неизвестный режим: выбери копирование или перемещение.".into())}
    Ok(json!({"ok":true,"mode":mode,"name":name.to_string_lossy()}))
}
fn file_operation(root:&Path,body:&str,operation:&str)->Result<Value,String>{
    let v:Value=serde_json::from_str(body).map_err(|e|e.to_string())?;
    match operation {
        "create"=>{let parent=v["path"].as_str().unwrap_or("");let (dir,name)=safe_parent_and_name(root,parent,v["name"].as_str().unwrap_or(""))?;let dest=dir.join(&name);if v["kind"].as_str()==Some("folder"){fs::create_dir(&dest).map_err(|e|format!("Не удалось создать папку: {e}"))?;}else{std::fs::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e|format!("Не удалось создать файл: {e}"))?;}Ok(json!({"ok":true,"name":name}))},
        "rename"=>{let rel=v["path"].as_str().unwrap_or("");let source=safe_existing_entry(root,rel)?;let parent_rel=Path::new(rel).parent().unwrap_or(Path::new("")).to_string_lossy().replace('\\',"/");let (parent,name)=safe_parent_and_name(root,&parent_rel,v["name"].as_str().unwrap_or(""))?;let dest=parent.join(&name);if dest.exists(){return Err("Файл или папка с таким именем уже существует.".into());}fs::rename(source,&dest).map_err(|e|format!("Не удалось переименовать: {e}"))?;Ok(json!({"ok":true,"name":name}))},
        "delete"=>{let rel=v["path"].as_str().unwrap_or("");let source=safe_existing_entry(root,rel)?;let meta=fs::symlink_metadata(&source).map_err(|e|e.to_string())?;if meta.is_dir(){fs::remove_dir_all(&source).map_err(|e|format!("Не удалось удалить папку: {e}"))?;}else{fs::remove_file(&source).map_err(|e|format!("Не удалось удалить файл: {e}"))?;}Ok(json!({"ok":true}))},
        _=>Err("Неизвестная операция с файлом.".into())
    }
}
fn read_server_file(root:&Path,relative:&str)->Result<Value,String>{
    const LIMIT:u64=8*1024*1024;let base=root.canonicalize().map_err(|e|e.to_string())?;let file=base.join(relative).canonicalize().map_err(|e|format!("Не удалось открыть файл: {e}"))?;if !file.starts_with(&base)||!file.is_file(){return Err("Файл находится вне рабочей папки или недоступен.".into());}
    let meta=fs::metadata(&file).map_err(|e|e.to_string())?;if meta.len()>LIMIT{return Err("Встроенный просмотр ограничен файлами до 8 МБ.".into());}let bytes=fs::read(&file).map_err(|e|e.to_string())?;let ext=file.extension().and_then(|e|e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mime=match ext.as_str(){"png"=>Some("image/png"),"jpg"|"jpeg"=>Some("image/jpeg"),"gif"=>Some("image/gif"),"webp"=>Some("image/webp"),"svg"=>Some("image/svg+xml"),"pdf"=>Some("application/pdf"),"mp3"=>Some("audio/mpeg"),"ogg"=>Some("audio/ogg"),"wav"=>Some("audio/wav"),"mp4"=>Some("video/mp4"),"webm"=>Some("video/webm"),_=>None};
    let rel=base.strip_prefix(&base).ok().and_then(|_|file.strip_prefix(&base).ok()).unwrap_or(Path::new(relative)).to_string_lossy().replace('\\',"/");
    if let Some(mime)=mime{let kind=if mime.starts_with("image/"){"image"}else if mime=="application/pdf"{"pdf"}else if mime.starts_with("audio/"){"audio"}else{"video"};return Ok(json!({"kind":kind,"mime":mime,"path":rel,"name":file.file_name().unwrap_or_default().to_string_lossy(),"data":format!("data:{mime};base64,{}",BASE64.encode(bytes))}));}
    match String::from_utf8(bytes){Ok(text)=>Ok(json!({"kind":"text","path":rel,"name":file.file_name().unwrap_or_default().to_string_lossy(),"content":text})),Err(e)=>Ok(json!({"kind":"binary","path":rel,"name":file.file_name().unwrap_or_default().to_string_lossy(),"size":meta.len(),"preview":format!("Бинарный файл: {} байт. Нельзя безопасно редактировать как текст.",meta.len()),"sample":BASE64.encode(&e.into_bytes()[..meta.len().min(32) as usize])}))}
}
fn write_server_file(root:&Path,relative:&str,content:&str)->Result<(),String>{
    const LIMIT:usize=8*1024*1024;if content.len()>LIMIT{return Err("Сохранение ограничено текстовыми файлами до 8 МБ.".into());}
    let base=root.canonicalize().map_err(|e|e.to_string())?;let file=base.join(relative).canonicalize().map_err(|e|e.to_string())?;if !file.starts_with(&base)||!file.is_file(){return Err("Файл вне рабочей папки или недоступен.".into());}
    if !file.starts_with(base.join("backups")){let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();let backup=base.join("backups").join(format!("file-edit-{stamp}"));let rel=file.strip_prefix(&base).map_err(|e|e.to_string())?;let dst=backup.join(rel);if let Some(parent)=dst.parent(){fs::create_dir_all(parent).map_err(|e|e.to_string())?;}fs::copy(&file,&dst).map_err(|e|format!("Не удалось сделать резервную копию перед сохранением: {e}"))?;}
    fs::write(file,content).map_err(|e|format!("Не удалось сохранить файл: {e}"))
}
fn browse_files(root:&Path,relative:&str)->Result<Value,String>{
    let base=root.canonicalize().map_err(|e|format!("Server folder is unavailable: {e}"))?;
    let target=if relative.trim().is_empty(){base.clone()}else{base.join(relative).canonicalize().map_err(|e|e.to_string())?};
    if !target.starts_with(&base)||!target.is_dir(){return Err("Folder is outside the selected server directory or does not exist.".into());}
    let mut entries=Vec::new();
    for entry in fs::read_dir(&target).map_err(|e|e.to_string())?.flatten(){
        let path=entry.path();let name=entry.file_name().to_string_lossy().to_string();let is_dir=path.is_dir();
        entries.push(json!({"name":name,"dir":is_dir,"size":if is_dir{0}else{entry.metadata().map(|m|m.len()).unwrap_or(0)}}));
    }
    entries.sort_by(|a,b|a["dir"].as_bool().cmp(&b["dir"].as_bool()).reverse().then_with(||a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase())));
    Ok(json!({"path":relative,"entries":entries}))
}
fn copy_dropped_files(root:&Path,relative:&str,raw_paths:&[String])->Result<Value,String>{
    let base=root.canonicalize().map_err(|e|e.to_string())?;
    let target=if relative.is_empty(){base.clone()}else{base.join(relative).canonicalize().map_err(|e|e.to_string())?};
    if !target.starts_with(&base)||!target.is_dir(){return Err("The drop target is outside the selected server folder.".into());}
    let mut copied=Vec::new();
    for raw in raw_paths{
        let src=PathBuf::from(raw).canonicalize().map_err(|e|format!("Cannot access dropped item: {raw}: {e}"))?;
        if !src.is_file(){return Err(format!("Only files can be dropped directly: {}",src.display()));}
        let name=src.file_name().ok_or("Dropped file has no name")?;
        let mut dest=target.join(name);
        if dest.exists(){
            let stem=src.file_stem().and_then(|s|s.to_str()).unwrap_or("file");
            let ext=src.extension().and_then(|s|s.to_str()).unwrap_or("");
            let mut n=2u32;
            loop{let candidate=if ext.is_empty(){target.join(format!("{stem} ({n})"))}else{target.join(format!("{stem} ({n}).{ext}"))};if !candidate.exists(){dest=candidate;break}n+=1;}
        }
        fs::copy(&src,&dest).map_err(|e|format!("Failed to copy {}: {e}",src.display()))?;
        copied.push(dest.file_name().unwrap_or_default().to_string_lossy().to_string());
    }
    Ok(json!({"ok":true,"files":copied,"target":target.to_string_lossy()}))
}
fn notify_drop(paths:Vec<PathBuf>){
    let payload=json!({"paths":paths.iter().map(|p|p.to_string_lossy().to_string()).collect::<Vec<_>>() }).to_string();
    if let Ok(mut stream)=TcpStream::connect("127.0.0.1:4173"){
        let _=write!(stream,"POST /api/files/drop HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",payload.len(),payload);
    }
}
fn server_root() -> PathBuf {
    if let Some(arg) = std::env::args().nth(1) { return PathBuf::from(arg); }
    if let Some(saved) = saved_server_root() { return saved; }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") { return PathBuf::from(local).join("Haven").join("server"); }
    PathBuf::from("./server")
}

fn start_controller_on(root: PathBuf, port: u16) -> Result<(), String> {
    fs::create_dir_all(&root).map_err(|e| format!("Не удалось создать папку сервера {}: {e}", root.display()))?;
    let state = Arc::new(Mutex::new(State { root, child: None, started_at: None, last_exit_code: None, launch_count: 0, crash_count: 0, logs: String::from("[manager] Ready. Select a server folder and add server.jar.\n"), browse_path: String::new(), files_active: false, discord: discord::Session::default() }));
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(listener) => listener,
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            #[cfg(windows)] log_startup(&format!("Port {port} is already occupied; reusing the already-running local Haven controller and continuing startup."));
            #[cfg(not(windows))] eprintln!("Port {port} is already occupied; reusing the existing local controller.");
            return Ok(());
        }
        Err(error) => return Err(format!("Не удалось занять локальный порт {port}: {error}")),
    };
    let restore_state = state.clone();
    thread::spawn(move || { let mut guard = restore_state.lock().unwrap(); if let Err(error) = discord::restore_or_refresh(&mut guard.discord) { guard.logs.push_str(&format!("\n[discord] Session restore: {error}\n")); } });
    thread::spawn(move || { for stream in listener.incoming().flatten() { let state = state.clone(); thread::spawn(move || handle(stream, state)); } });
    Ok(())
}

#[cfg(windows)]
fn log_startup(message: &str) {
    use std::io::Write as _;
    let path = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Haven").join("logs").join("haven-host.log");
    if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let _ = writeln!(file, "[{stamp}] {message}");
    }
}

/// Run the standalone local Host process without creating a desktop window.
pub fn run_host() {
    #[cfg(windows)] log_startup("[host] Starting standalone Haven Host process.");
    let root = server_root();
    if std::net::TcpListener::bind("127.0.0.1:4174").is_err() {
        let error = "Порт Haven Host 4174 уже занят. Возможно, Host уже запущен.";
        #[cfg(windows)] log_startup(&format!("[host] {error}"));
        #[cfg(not(windows))] eprintln!("{error}");
        std::process::exit(1);
    }
    if let Err(error) = start_controller_on(root, 4174) {
        #[cfg(windows)] log_startup(&format!("[host] Startup failed: {error}"));
        #[cfg(not(windows))] eprintln!("{error}");
        std::process::exit(1);
    }
    #[cfg(windows)] log_startup("[host] Local Host API is running in standalone mode; UI is provided by Haven Client.");
    println!("Haven Host API is running locally at http://127.0.0.1:4174");
    loop { thread::park(); }
}

#[cfg(test)]
mod spark_tests {
    use super::parse_spark_tps;
    #[test]
    fn parses_spark_tps_output_after_other_log_lines() {
        let log = "noise\n[MC] [spark] TPS from last 1m, 5m, 15m: 19.8, 20.0, 19.9\nmore noise";
        let value = parse_spark_tps(log).expect("TPS record");
        assert_eq!(value["available"], true);
        assert_eq!(value["tps_1m"].as_f64(), Some(19.8));
        assert_eq!(value["tps_15m"].as_f64(), Some(19.9));
    }
    #[test]
    fn does_not_invent_tps_when_no_spark_sample_exists() {
        assert!(parse_spark_tps("server starting\nTPS unknown").is_none());
    }
    #[test]
    fn trims_valid_console_command() {
        assert_eq!(super::validate_console_command("  list  ").unwrap(), "list");
    }
    #[test]
    fn rejects_empty_multiline_and_oversized_commands() {
        assert!(super::validate_console_command("  ").is_err());
        assert!(super::validate_console_command("say hi\nstop").is_err());
        assert!(super::validate_console_command(&"x".repeat(4097)).is_err());
    }
}
