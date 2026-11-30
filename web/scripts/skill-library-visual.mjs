import {withBrowser,assert} from './ui-smoke-utils.mjs'

// Drive the actual React workspace, not hand-authored HTML. The backend
// responses are deterministic fixtures; real HTTP persistence is checked by
// tests/e2e/skills_lifecycle.rs.
await withBrowser('skill-library-visual',async({page,db,url})=>{
 await page.goto(url+'/#/extensions')
 await page.getByRole('button',{name:/^스킬$|^Skills$/}).click()
 await page.getByRole('heading',{name:/스킬 라이브러리|Skill library/}).waitFor()

 const source=page.getByRole('heading',{name:'contract-audit'})
 await source.waitFor()
 assert.equal(db.skills.length,0)
 await page.getByRole('button',{name:/라이브러리에 추가|Add to library/}).click()
 await page.getByRole('button',{name:/^활성화$|^Enable$/}).waitFor()
 assert.equal(db.skills.length,1,'import must create exactly one draft')
 assert.equal(db.skills[0].status,'draft')
 assert.equal(db.skills[0].enabled,false)

 await page.getByRole('button',{name:/^활성화$|^Enable$/}).click()
 await page.getByRole('button',{name:/^비활성화$|^Disable$/}).waitFor()
 assert.equal(db.skills[0].enabled,true,'UI must persist enabled=true')
 assert.equal(db.skills[0].status,'approved','UI must exit draft state before enabling')

 await page.getByRole('button',{name:/^비활성화$|^Disable$/}).click()
 await page.getByRole('button',{name:/^활성화$|^Enable$/}).waitFor()
 assert.equal(db.skills[0].enabled,false)
 assert.equal(db.skills[0].status,'draft')

 await page.getByRole('button',{name:/스킬 만들기|Create skill/}).click()
 const editor=page.getByRole('region',{name:/스킬 편집|Skill editor/})
 await editor.waitFor()
 await editor.locator('input').first().fill('Independent reviewer')
 await editor.locator('textarea').first().fill('Review only the current workspace changes.')
 await editor.getByRole('button',{name:/^저장$|^Save$/}).click()
 await page.getByRole('heading',{name:'Independent reviewer'}).waitFor()
 assert.equal(db.skills.length,2)
 assert.equal(db.skills[1].name,'Independent reviewer')

 const search=page.getByRole('textbox',{name:/스킬 검색|Search skills/})
 await search.fill('not-an-existing-skill')
 await page.getByText(/표시할 스킬이 없습니다|No skills match this view/).waitFor()
 await search.fill('Independent reviewer')
 await page.getByRole('heading',{name:'Independent reviewer'}).waitFor()
 assert.equal(await page.getByRole('heading',{name:'contract-audit'}).count(),0)

 const width=await page.evaluate(()=>({
  viewport:document.documentElement.clientWidth,
  scroll:document.documentElement.scrollWidth
 }))
 assert.ok(width.scroll<=width.viewport+2,'Skill library must not overflow horizontally: '+JSON.stringify(width))
},[{width:1280,height:800},{width:390,height:844}])
