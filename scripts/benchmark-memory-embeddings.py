import json, time, urllib.request, math, statistics
BASE='http://127.0.0.1:11434/api/embed'
CASES=[
('What food must be avoided due to allergy?', '땅콩 알레르기가 있으니 음식에 땅콩이 들어가면 피해야 한다.', ['참깨 알레르기가 있어 참깨가 든 음식은 피한다.','매주 금요일 오전 회의를 선호한다.']),
('When should the weekly project sync happen?', '프로젝트 주간 회의는 매주 금요일 오전으로 잡는다.', ['주간 팀 회의는 매주 금요일 아침에 진행한다.','알림은 밤 10시 이후에 끈다.']),
('How should answers be written?', '답변은 짧고 정확하게, 한국어로 작성한다.', ['긴 설명보다 간결하고 정확한 한국어 답변을 원한다.','프로젝트 회의는 금요일 오전이다.']),
('Which local service port is reserved for the API?', '개발 API 서버는 로컬 4317 포트를 사용한다.', ['로컬 API는 4317번 포트에서 실행한다.','로그 파일은 매일 자정에 회전한다.']),
('How does the user want changes delivered?', '파일을 수정하기 전에 변경 범위를 먼저 확인하고, 결과를 요약해 준다.', ['코드를 바꾸기 전 영향을 설명하고 마지막에 결과를 정리한다.','응답은 한국어로 간결하게 쓴다.']),
('Where should model credentials be stored?', '모델 API 키는 소스 코드나 저장소에 넣지 말고 시스템 키체인에 둔다.', ['인증 키는 코드에 저장하지 않고 OS 키체인에 보관한다.','주간 동기화는 매주 월요일이다.']),
('What should happen when a dependency installation fails?', '의존성 설치가 실패하면 오류 로그를 남기고 원인을 해결한 뒤 재시도한다.', ['패키지 설치 오류는 기록하고 원인을 수정한 후 다시 설치한다.','API 서버는 4317 포트를 쓴다.']),
('Which branch is preferred for the current desktop layout?', '메뉴와 모델 설정 화면은 브랜치 2의 구성을 기준으로 유지한다.', ['현재 데스크톱 메뉴 구성은 브랜치 2 형태를 따른다.','정기 회의는 금요일 오전이다.']),
('What is the preferred backup cadence?', '개발 데이터베이스는 매일 밤 자동 백업한다.', ['매일 자정에 데이터베이스 사본을 백업한다.','코드 수정 전 변경 범위를 설명한다.']),
('How should old project names be handled?', '제품 이름을 바꾸면 실행 파일, 화면 문구, 설정 키와 문서에서 이전 이름을 제거한다.', ['제품 리네임 뒤에 바이너리 이름과 UI, config, 문서의 구 명칭을 모두 정리한다.','응답은 한국어로 짧게 쓴다.']),
('Does the user want external paid inference by default?', '유료 외부 추론은 기본값으로 사용하지 말고 로컬 모델을 우선한다.', ['기본 추론 경로는 무료 로컬 모델이어야 한다.','데이터베이스는 매일 밤 백업한다.']),
('How should a plugin become usable?', '플러그인을 설치하면 설정이 필요한 경우를 제외하고 바로 활성화되어야 한다.', ['설치 버튼 한 번으로 플러그인을 켜고 곧바로 사용할 수 있어야 한다.','API 키는 시스템 키체인에 둔다.']),
]

def embed(model, texts):
    req=urllib.request.Request(BASE, data=json.dumps({'model':model,'input':texts}).encode(), headers={'Content-Type':'application/json'})
    t=time.perf_counter()
    with urllib.request.urlopen(req,timeout=120) as r: payload=json.load(r)
    return payload['embeddings'],(time.perf_counter()-t)*1000

def terms(text):
    out=set(); words=[w for w in ''.join(c.lower() if c.isalnum() else ' ' for c in text).split() if len(w)>1]
    for w in words:
        out.add('w:'+w)
        if any('가'<=c<='힣' for c in w): out.update('g:'+w[i:i+2] for i in range(len(w)-1))
    compact=''.join(c.lower() for c in text if c.isalnum())
    out.update('c:'+compact[i:i+3] for i in range(len(compact)-2))
    return out

def score(a,b):
    dot=sum(x*y for x,y in zip(a,b)); na=math.sqrt(sum(x*x for x in a)); nb=math.sqrt(sum(x*x for x in b))
    return dot/(na*nb) if na and nb else -1

queries=[x[0] for x in CASES]
docs=[]; gold=[]
for q,g,neg in CASES:
    gold.append(len(docs));docs.append(g);docs.extend(neg)
alltexts=queries+docs
for model in ['qwen3-embedding:0.6b','embeddinggemma-2:270m-q8_0-text']:
    modeltexts=alltexts if model.startswith('qwen3') else [f'task: search result | query: {q}' for q in queries]+[f'title: none | text: {d}' for d in docs]
    try:
        vectors,cold=embed(model,modeltexts)
        qv=vectors[:len(queries)]; dv=vectors[len(queries):]
        qterms=[terms(q) for q in queries]; dterms=[terms(d) for d in docs]
        rr=[]; hit=0
        for qi,(query,gidx,vec) in enumerate(zip(queries,gold,qv)):
            ranked=[]
            for di,dvec in enumerate(dv):
                lex=len(qterms[qi]&dterms[di])/math.sqrt(max(1,len(qterms[qi]))*max(1,len(dterms[di])))
                dense=(score(vec,dvec)+1)/2
                ranked.append((.7*dense+.3*lex,di))
            ranked.sort(reverse=True)
            ranks=[i+1 for i,(_,di) in enumerate(ranked) if di==gidx]
            r=ranks[0] if ranks else 999;rr.append(r);hit+=r==1
        # Repeated calls use exact same strings (Ollama daemon/cache state warmed).
        _,warm=embed(model,modeltexts)
        mrr=sum(1/r if r<=5 else 0 for r in rr)/len(rr)
        print(json.dumps({'model':model,'queries':len(CASES),'candidateMemories':len(docs),'top1':hit,'recallAt5':sum(r<=5 for r in rr),'mrrAt5':round(mrr,4),'goldRanks':rr,'batchLatencyMsFirst':round(cold,1),'batchLatencyMsWarm':round(warm,1),'embeddingDim':len(vectors[0])},ensure_ascii=False))
    except Exception as e: print(json.dumps({'model':model,'error':str(e)}))
