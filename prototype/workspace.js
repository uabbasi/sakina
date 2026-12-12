'use strict';
// All fixtures in this preview are fictional.
const portfolio = {
  id:'all', name:'Portfolio', children:[
    {id:'growth',name:'Growth',children:[
      {id:'us',name:'US equities',children:[
        {id:'broad',name:'Broad market fund',value:52800,base:45800,move:1900,cost:43000},
        {id:'small',name:'Small company fund',value:13400,base:12700,move:800,cost:11900}
      ]},
      {id:'international',name:'International equities',children:[
        {id:'world',name:'International index fund',value:22400,base:21300,move:650,cost:20200}
      ]}
    ]},
    {id:'defensive',name:'Defensive',children:[
      {id:'bonds',name:'Bonds',children:[
        {id:'treasury',name:'Treasury ladder',value:24900,base:24100,move:570,cost:24100},
        {id:'core',name:'Core bond fund',value:14000,base:14800,move:400,cost:14500}
      ]},
      {id:'cash',name:'Cash',children:[
        {id:'reserve',name:'Cash reserve',value:25500,base:23100,move:2400,cost:25500}
      ]}
    ]},
    {id:'real',name:'Real assets',children:[
      {id:'property',name:'Property',children:[
        {id:'reit',name:'Property fund',value:19600,base:16800,move:300,cost:16500}
      ]},
      {id:'metals',name:'Precious metals',children:[
        {id:'gold',name:'Gold fund',value:12020,base:10700,move:100,cost:10700}
      ]}
    ]}
  ]
};
let financeTab='Overview';
let stopAtlas=null, atlasSelection;
const dollars=n=>new Intl.NumberFormat('en-US',{style:'currency',currency:'USD',maximumFractionDigits:0}).format(n);
function segmented(label,options,value,attr){
  return `<div class="segmented" role="group" aria-label="${label}">${options.map(x=>`<button type="button" data-${attr}="${x}" aria-pressed="${x===value}">${x}</button>`).join('')}</div>`;
}
function valueStrip(values){
  return `<div class="strip">${values.map(([label,value,detail])=>`<div class="card sample-surface"><span class="small">${label}</span><strong>${value}</strong>${detail?`<span class="small">${detail}</span>`:''}</div>`).join('')}</div>`;
}
const sampleHoldings=portfolio.children.flatMap(group=>group.children.flatMap(assetClass=>assetClass.children.map(holding=>({...holding,class:assetClass.name}))));
const sampleWorth=sampleHoldings.reduce((total,holding)=>total+holding.value,0);
function createAtlasSample(){
  const count=410,end=Date.UTC(2026,10,20);
  const days=Array.from({length:count},(_,i)=>new Date(end-(count-1-i)*86400000).toISOString().slice(0,10));
  const holdings=sampleHoldings.map((h,j)=>{
    const tradeDay=count-17-j*2;
    const val=days.map((_,i)=>{
      const t=i/(count-1), movement=h.value-h.base, wiggle=Math.sin(i/8+j)*h.value*.025+Math.sin(i/3.7+j)*h.value*.008;
      const slow=i<count-31?(t-1)*h.value*.18:0;
      const shock=i>count-20&&i<count-11?-h.value*.021:0;
      return Math.round(h.value-movement*(1-t)*3.3+slow+(wiggle+shock)*Math.min(1,(count-1-i)/4)-(i<tradeDay?h.move:0));
    });
    return {name:h.name,class:h.class,kind:'priced',val,moved:days.map((_,i)=>i<tradeDay?0:h.move),cost:days.map((_,i)=>i<tradeDay?h.cost-h.move:h.cost),events:[{here:true,i:tradeDay,d:days[tradeDay],type:'Buy',buy:true,units:h.move/100,price:100,account:'Example brokerage'}]};
  });
  const recorded=days.flatMap((day,i)=>day.endsWith('-28')?[[day,holdings.reduce((total,h)=>total+h.val[i],0)]]:[]);
  return {days,holdings,recorded,trades_through:days.at(-1),allocation_groups:Object.fromEntries(portfolio.children.map(g=>[g.name,g.children.map(c=>c.name)]))};
}
function financeDesk(){
  const tabs=segmented('Finance views',['Overview','Portfolio Atlas'],financeTab,'finance-tab');
  if(financeTab==='Portfolio Atlas')return `<div class="desk-row">${tabs}</div><section class="atlas sample-surface"><div class="desk-row"><h2 class="a-title">Portfolio Atlas</h2><span class="tag">Sample data</span></div><div class="a-rule2"></div><div class="a-app" id="atlas-surface"></div></section>`;
  return `<div class="desk-row">${tabs}</div>`+valueStrip([['Portfolio',dollars(sampleWorth),'8 sample holdings'],['Spending this month','$2,410','of $3,200 planned'],['Cash reserve','$25,500','8.4 months of essentials']])
    +`<div class="grid work-grid"><section class="card"><div class="card-head"><h2>Explore your investments</h2></div><p class="small">See what you own, what changed, and what contributed to the move.</p><div class="card-foot"><button class="primary" data-finance-tab="Portfolio Atlas">Open Portfolio Atlas</button></div></section>
    <section class="card"><div class="card-head"><h2>Add your numbers</h2></div><p class="small">Start with a statement or connect an existing Tiller sheet.</p><div class="card-foot"><button class="primary" data-module="Statements">See what to download</button><button data-module="Tiller">Connect Tiller</button></div></section></div>
    <section class="card atlas-under"><div class="desk-row"><h2>Export and reports</h2></div><p class="small">Take a snapshot to a spreadsheet or keep a local copy.</p><div class="card-foot"><button data-module="Google Sheets">Export to Google Sheets</button><button data-action="export-csv">Download sample CSV</button></div></section>
    <section class="card atlas-under sample-surface"><div class="desk-row"><h2>Planning and household finances</h2><span class="tag">Sample</span></div><div class="desk-row">${Object.keys(financeNotes).map(name=>`<button data-finance-detail="${name}">${name}</button>`).join('')}</div></section>`;
}
const financeNotes={
  'Cash flow':['Income','$5,850','Spending','$2,410','Available after expenses','$3,440'],
  'Cash cushion':['Cash reserve','$25,500','Monthly essentials','$3,050','Coverage','8.4 months'],
  'Retirement Lab':['Compare','Three retirement dates','Change','Spending and savings assumptions','Review','Tradeoffs and tax estimates'],
  'Quarterly review':['Holdings','Open positions and changes','Spending','Actuals against plan','Decisions','Notes for the next review']
};
const trendGroups=[
  ['Health',[
    ['Sleep','7.6 h','▲ 0.4',[3,4,5,4,6,5,7,6,5,7,6,8]],
    ['Sleep efficiency','94%','▲ 2',[3,4,5,5,5,6,6,6,7,7,7,8]],
    ['Resting heart rate','61 bpm','▼ 2',[8,7,7,6,7,6,6,7,5,6,5,4]],
    ['Heart rate variability','38 ms','▲ 4',[3,6,3,4,6,5,4,5,5,5,6,7]],
    ['Steps','6,208','▲ 740',[4,5,3,5,6,4,5,7,4,6,7,8]],
    ['Active minutes','24 min','▲ 5',[4,5,4,5,6,7,5,6,7,6,7,8]]
  ]],
  ['Tasks',[
    ['Overdue tasks','3','▼ 2',[8,7,7,5,6,5,4,3]],
    ['Suggestions waiting','4','▲ 1',[2,3,3,4,3,4,3,4]]
  ]],
  ['Money',[
    ['Spending pace','92%','▼ 4',[8,7,5,6,6,5]],
    ['Cash cushion','8.4 mo','▲ 0.2',[4,5,5,6,6,7]],
    ['Portfolio value','$184,620','▲ $2,140',[4,5,6,5,6,8]]
  ]]
];
function trendStrip(){
  return `<section class="card sample-surface weekly-trends"><div class="desk-row"><h2>This week against the last four</h2><span class="tag">Sample data</span></div><p class="small trend-summary">Seven-day average · change from prior four weeks · one bar per week</p><div class="trend-groups">${trendGroups.map(([name,rows])=>`<section><h3>${name}</h3>${name==='Health'?'<div class="sleep-summary"><span class="small">LAST NIGHT</span><br><strong>7h 42m asleep</strong> <span class="small">95% efficiency</span></div>':''}<ul class="trend-list">${rows.map(([label,value,delta,bars])=>`<li><span>${label}</span><strong>${value}</strong><span class="small">${delta}</span><span class="minibars" aria-hidden="true">${bars.map(height=>`<i style="height:${height*11}%"></i>`).join('')}</span></li>`).join('')}</ul>${name==='Tasks'?'<p class="small trend-extra">Longest overdue</p><ul class="rows"><li>Renew the library card</li><li>Submit an expense receipt</li></ul>':''}</section>`).join('')}</div><div class="trend-focus"><span><small>WEEKLY FOCUS</small>Protect one lunch break</span><span><small>OPEN DECISION</small>Compare backup options</span><span><small>FOLLOW-UP</small>Review the monthly budget</span></div></section>`;
}
