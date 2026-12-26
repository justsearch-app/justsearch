'use strict';
// What a file says about itself, beside its text: who saved a Word file, who sent a mail. Asked for
// in the menu of a result and shown over the window, never as text on the row.
const Properties=(()=>{
 let asked=null;
 const has=row=>['docx','mail'].includes(row.kind);
 // it: a result, or {ticket, kind, file:{full}}. still: whether somebody waits for it when it comes.
 function open(row,still=()=>true){
  asked={id:++request,row,still,back:document.activeElement};
  send({kind:'read',job:{id:asked.id,ticket:row.ticket,line:1}});
 }
 function receive(data){
  if(!asked||data.id!==asked.id||data.ticket!==asked.row.ticket)return;
  const {row,still,back}=asked,r=data.body;asked=null;
  // Another search came meanwhile, or the file is gone.
  if(!still())return;
  if(data.error){tell(told(data.error));return}
  propertySheet(r.creator_property||r.from_property||{},row.file.full,row.kind==='mail'?{subject:r.subject_property,scans:r.scan_labels}:null,t('Close'),
   ()=>(back?.isConnected&&back!==document.body?back:input).focus({preventScroll:true}));
 }
 hear('reading',receive);
 return {has,open};
})();
// Only used in a chosen email's property dialog, never in the copied source.
function appendScanLabels(dialog,scans){
 dialog.append(make('h3','',t('Scans in this mail')));
 if(!scans?.first?.length){
    dialog.append(make('p','aside',t('No scans are listed in this mail. It can have other attachments.')));
    return;
 }
 const list=make('ul','scanNames');
 for(const [name,count] of scans.first){
    const item=make('li','');
    item.append(make('bdi','',name??t('Label too long to display')),', '+many(count,'{n} page','{n} pages'));
    list.append(item);
 }
 dialog.append(list);
 if(scans.first.length<scans.total)dialog.append(make('p','aside',t('The first {n} of {all}.',{n:num(scans.first.length),all:num(scans.total)})));
}
function propertySheet(property,path,mail,leave,after){
   const dialog=make('dialog','propertyInspector');
   dialog.setAttribute('aria-label',t('File properties for {file}',{file:path}));
   const title=make('h2','',t('File properties'));title.tabIndex=-1;
   dialog.append(title,make('bdi','propertyPath',path));
   const fieldName=mail?t('Sender saved in the mail'):t('Author saved in the file');
   const values=[];
   const showValue=(name,text)=>{
      const label=make('label','',name),value=make('textarea','savedCreator');
      value.readOnly=true;value.rows=2;value.value=text;
      value.setAttribute('aria-label',name);label.append(value);dialog.append(label);values.push(value);
   };
   if(typeof property.value==='string'){
      showValue(fieldName,property.value);
      dialog.append(make('p','aside',mail?t('An address or a second sender can be missing here.'):t('It can come from a template, so somebody else may have written the file.')));
   }else dialog.append(make('p','aside',mail
      ?(property.long?t('The sender is too long to show.'):t('No sender is saved in this mail.'))
      :(property.long?t('The author is too long to show.'):t('No author is saved in this file.'))));
   if(mail){
      if(typeof mail.subject?.value==='string'){
         showValue(t('Subject saved in the mail'),mail.subject.value);
         dialog.append(make('p','aside',t('A long subject can be shortened here.')));
      }else dialog.append(make('p','aside',mail.subject?.long?t('The subject is too long to show.'):t('No subject is saved in this mail.')));
      if(mail.scans?.first?.length)appendScanLabels(dialog,mail.scans);
   }
   const close=()=>dialog.close();
   const back=button(leave,close);dialog.append(back);
   // Keep the inspection keyboard route local, including WebKit's browser focus stop.
   const off=Escape.add(close);
   dialog.addEventListener('keydown',e=>{
      e.stopPropagation();
      // Linux WebKit can report Shift+Tab as key Unidentified, with physical code Tab.
      if(e.key!=='Tab'&&e.code!=='Tab')return;
      const first=values[0]||back;
      if(e.shiftKey&&(document.activeElement===first||document.activeElement===title)){e.preventDefault();back.focus()}
      else if(!e.shiftKey&&document.activeElement===back){e.preventDefault();first.focus()}
   });
   dialog.addEventListener('cancel',e=>{e.preventDefault();close()});
   const fit=()=>{for(const value of values){value.style.height='auto';value.style.height=Math.min(value.scrollHeight+4,Math.max(80,innerHeight*(values.length>1 ? .24 : .35)))+'px'}};
   dialog.addEventListener('close',()=>{
      window.removeEventListener('resize',fit);off();dialog.remove();after();
   },{once:true});
   document.body.append(dialog);dialog.showModal();fit();window.addEventListener('resize',fit);
   title.focus({preventScroll:true});
}
