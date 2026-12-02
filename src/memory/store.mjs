import {DatabaseSync} from "node:sqlite";
import {mkdirSync} from "node:fs";
import {dirname} from "node:path";
import {randomUUID} from "node:crypto";

// SQLite-backed product memory, NOT a conversation engine. Pi JSONL remains
// the single source of truth for transcript and agent state. Only facts the
// owner explicitly saves through the memory API are injected into Pi.
function inputError(message){return Object.assign(new Error(message),{status:400});}
function validateText(text){
  if(typeof text!=="string"||!text.trim()||text.length>2400)
    throw inputError("Memory must contain 1–2400 characters");
  return text.trim();
}
function validateId(id){
  if(typeof id!=="string"||!/^[0-9a-f-]{36}$/.test(id))throw inputError("Invalid memory ID");
  return id;
}
function grams(text){
  const unique=new Set();
  for(const match of text.normalize("NFKC").toLowerCase().matchAll(/[\p{L}\p{N}]+/gu)){
    const term=match[0];if(!term)continue;
    unique.add(term);
    if(/[^\x00-\x7F]/.test(term)&&term.length>2){
      for(let i=0;i<term.length-1;i++)unique.add(term.slice(i,i+2));
    }
    if(unique.size>=1200)break;
  }
  return [...unique].join(" ");
}
function searchExpression(query){
  return grams(query).split(" ").filter(x=>x.length>0).slice(0,35)
    .map(token=>'"'+token.replace(/"/g,"")+'"').join(" OR ");
}
export function openMemoryStore(filename){
  mkdirSync(dirname(filename),{recursive:true});
  const db=new DatabaseSync(filename,{timeout:5000});
  db.exec("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;");
  db.exec(`CREATE TABLE IF NOT EXISTS facts(
    id TEXT PRIMARY KEY,text TEXT NOT NULL,importance INTEGER NOT NULL DEFAULT 1,
    source_session TEXT,source_entry TEXT,version INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,updated_at INTEGER NOT NULL
  );`);
  db.exec(`CREATE TABLE IF NOT EXISTS revisions(
    fact_id TEXT NOT NULL,version INTEGER NOT NULL,text TEXT NOT NULL,
    saved_at INTEGER NOT NULL,PRIMARY KEY(fact_id,version),
    FOREIGN KEY(fact_id) REFERENCES facts(id) ON DELETE CASCADE
  );`);
  let fts=true;
  try{db.exec("CREATE VIRTUAL TABLE IF NOT EXISTS fact_fts USING fts5(id UNINDEXED, tokens);");}
  catch(error){fts=false;console.error("Pi memory FTS unavailable; using SQL fallback",error.message);}
  const select=db.prepare("SELECT id,text,importance,source_session AS sourceSession,source_entry AS sourceEntry,version,created_at AS createdAt,updated_at AS updatedAt FROM facts WHERE id=?");
  function insertFts(row){
    if(fts)db.prepare("INSERT INTO fact_fts(id,tokens) VALUES (?,?)").run(row.id,grams(row.text));
  }
  function removeFts(id){if(fts)db.prepare("DELETE FROM fact_fts WHERE id=?").run(id);}
  function find(id){return select.get(validateId(id))??null;}
  function add({text,importance=1,sourceSession=null,sourceEntry=null}){
    text=validateText(text);
    if(!Number.isInteger(importance)||importance<0||importance>3)
      throw inputError("Importance must be between 0 and 3");
    if(sourceSession!==null&&(typeof sourceSession!=="string"||!/^[A-Za-z0-9_-]{1,64}$/.test(sourceSession)))
      throw inputError("Invalid source session");
    if(sourceEntry!==null&&(typeof sourceEntry!=="string"||sourceEntry.length>120))
      throw inputError("Invalid source entry");
    const id=randomUUID(),now=Date.now();
    db.exec("BEGIN IMMEDIATE");
    try{
      db.prepare("INSERT INTO facts(id,text,importance,source_session,source_entry,created_at,updated_at) VALUES(?,?,?,?,?,?,?)")
        .run(id,text,importance,sourceSession,sourceEntry,now,now);
      insertFts({id,text});
      db.exec("COMMIT");
    }catch(error){db.exec("ROLLBACK");throw error;}
    return find(id);
  }
  function update(id,{text,importance}){
    id=validateId(id);
    const existing=find(id);
    if(!existing)throw Object.assign(new Error("Memory not found"),{status:404});
    const nextText=text===undefined?existing.text:validateText(text);
    const nextImportance=importance===undefined?existing.importance:importance;
    if(!Number.isInteger(nextImportance)||nextImportance<0||nextImportance>3)
      throw inputError("Importance must be between 0 and 3");
    db.exec("BEGIN IMMEDIATE");
    try{
      db.prepare("INSERT INTO revisions(fact_id,version,text,saved_at) VALUES(?,?,?,?)")
        .run(id,existing.version,existing.text,Date.now());
      db.prepare("UPDATE facts SET text=?,importance=?,version=?,updated_at=? WHERE id=?")
        .run(nextText,nextImportance,existing.version+1,Date.now(),id);
      removeFts(id);insertFts({id,text:nextText});
      db.exec("COMMIT");
    }catch(error){db.exec("ROLLBACK");throw error;}
    return find(id);
  }
  function remove(id){
    id=validateId(id);
    if(!find(id))throw Object.assign(new Error("Memory not found"),{status:404});
    db.exec("BEGIN IMMEDIATE");
    try{removeFts(id);db.prepare("DELETE FROM facts WHERE id=?").run(id);db.exec("COMMIT");}
    catch(error){db.exec("ROLLBACK");throw error;}
    return {deleted:true,id};
  }
  function list(limit=100){
    limit=Math.min(Math.max(1,Number(limit)||100),200);
    return db.prepare("SELECT id,text,importance,source_session AS sourceSession,source_entry AS sourceEntry,version,created_at AS createdAt,updated_at AS updatedAt FROM facts ORDER BY importance DESC,updated_at DESC LIMIT ?").all(limit);
  }
  function search(query,{limit=8}={}){
    if(typeof query!=="string"||query.length>400)throw inputError("Invalid memory search");
    if(!query.trim())return list(limit);
    limit=Math.min(Math.max(1,Number(limit)||8),40);
    if(fts){
      const expr=searchExpression(query);
      if(!expr)return [];
      return db.prepare(`SELECT f.id,f.text,f.importance,f.source_session AS sourceSession,
        f.source_entry AS sourceEntry,f.version,f.created_at AS createdAt,
        f.updated_at AS updatedAt,bm25(fact_fts) AS score
        FROM fact_fts JOIN facts f ON f.id=fact_fts.id
        WHERE fact_fts MATCH ? ORDER BY score ASC,importance DESC,updated_at DESC LIMIT ?`).all(expr,limit);
    }
    const terms=query.toLowerCase().split(/\s+/).slice(0,8).filter(Boolean);
    const matches=list(200).filter(f=>terms.some(term=>f.text.toLowerCase().includes(term)));
    return matches.slice(0,limit);
  }
  function revisions(id){
    validateId(id);
    return db.prepare("SELECT version,text,saved_at AS savedAt FROM revisions WHERE fact_id=? ORDER BY version DESC LIMIT 20").all(id);
  }
  return {add,update,remove,list,search,find,revisions,close:()=>db.close(),ftsEnabled:fts};
}
