'use strict';
// The same pages in German, for "So funktioniert es". The drawings are those of pages.js; the words of the buttons
// are those of the window in German (look: language/de.js), checks/guide.cjs holds them against each other.
const EN=require('./pages.js'),of=name=>EN.PAGES.find(p=>p.name===name+'.pdf');
const PIN=of('2 Keep a file').html.match(/<svg[^]*?<\/svg>/)[0],drawing=name=>of(name).html.match(/^<svg[^]*?<\/svg>/)[0];
const btn=(t,sign='')=>`<span class="btn">${sign}${t}</span>`;
// Some need another line than in English.
const page=(name,like,html,h=of(like).size[1])=>({...of(like),name:name+'.pdf',size:[of(like).size[0],h],html});
const PAGES=[
 page('1 Datei finden','1 Find a file',`${drawing('1 Find a file')}<p>Hier fehlt die Nummer 2. Ich weiß nur, worum es darin geht.</p><p>Geben Sie dieses Wort oben ins Suchfeld ein und öffnen Sie, was Sie finden.</p>`),
 page('2 Datei behalten','2 Keep a file',`<p>Gefunden! Das Wort Regenschirm steht nicht in meinem Namen, nur in meinem Text.</p><p>Drücken Sie jetzt oben ${btn('Behalten',PIN)}, dann bekomme ich meinen Platz neben den anderen.</p>`),
 page('3 Foto finden','3 Find a photo',`${drawing('3 Find a photo').replace('>March<','>März<')}<p>Die meisten Fotos wissen, wann sie aufgenommen wurden.</p><p>Suchen Sie nach diesem Datum, mit Jahr, und behalten Sie das Bild, das Ihnen am besten gefällt.</p>`),
 page('4 Textstelle behalten','4 Keep a passage',`<p>Klicken Sie mich an. Markieren Sie den Satz zwischen den Pfeilen und drücken Sie ${btn('Textstelle behalten')}.</p><p class="mark"><i>→</i> Oft reicht ein Satz. <i>←</i></p><p>Er wird eine Karte, die mit mir verbunden ist.</p>`,345),
 page('5 Mehrere kopieren','5 Copy several',`${drawing('5 Copy several')}<p>Ziehen Sie auf der freien Fläche einen Rahmen um ein paar Karten.</p><p>Drücken Sie unten ${btn('Kopieren')} und fügen Sie die Dateien in eine Mail oder einen Ordner ein.</p>`),
 page('Was Downloads bringen','What Settings can add',`<p>Dieselbe Suche, ohne und mit dem jeweiligen Download.</p>
  <table><tr><th>Sie suchen nach<th>Ohne<th>Mit
  <tr><td>Geburtsurkunde<td>Dateien, in denen das Wort steht<td><b>Text in Scans</b>: auch die gescannte<small>wenige MB pro Sprache</small>
  <tr><td>Heizkosten<td>Dateien, in denen das Wort steht<td><b>Suche nach Bedeutung</b>: auch Ihre Gasrechnung<small>164 MB</small>
  <tr><td>Berge im Schnee<td>Fotos, in denen oder in deren Namen das steht<td><b>Was Bilder zeigen</b>: die Fotos, auf denen sie zu sehen sind<small>316 MB</small>
  <tr><td>bis Freitag<td>Aufnahmen, die so heißen<td><b>Gesprochenes in Aufnahmen</b>: die, in der es gesagt wird<small>554 MB</small></table>
  <p>Alle vier arbeiten auf diesem Computer. Ihre Dateien werden nirgendwohin geschickt.</p>`,730),
 page('Was die Schalter bewirken','What the switches do',`<table><tr><th>In den Einstellungen<th>An<th>Aus
  <tr><td>Neue Dateien lesen<td>Neues und Geändertes wird gefunden<td>Gefunden wird, was bisher gelesen ist
  <tr><td>Auch wenn JustSearch geschlossen ist<td>Liest im Hintergrund weiter. Im Akkubetrieb warten Scans<td>Lesen endet mit dem Fenster
  <tr><td>Schneller lesen<td>Früher fertig, anderes wird langsamer<td>Dauert länger, anderes bleibt schnell
  <tr><td>Seitenbilder in den Ergebnissen<td>Sie sehen die Seite<td>Sie sehen nur die Dateiart, etwa PDF
  <tr><td>Von überall öffnen<td>Strg Alt J öffnet JustSearch<td>Sie öffnen es wie andere Programme</table>
  <p><b>KI-Assistenten:</b> Ein verbundener kann den Text jeder Datei lesen, die JustSearch gelesen hat. Was er liest, kann zu seinem Anbieter gelangen.</p>`,740),
 page('Spaces wechseln','Switch Spaces',`<p>Klicken Sie oben auf ${btn('So funktioniert es ⌄')}. Dort stehen alle Ihre Spaces.</p><p>${btn('Neuer Space')} legt einen leeren an, etwa für eine Reise oder die Steuer.</p>`),
 page('Space entfernen','Remove a Space',`<p>Klicken Sie oben auf seinen Namen, dann auf ${btn('Entfernen')}. Ihre Dateien bleiben, wo sie sind.</p><p>Auch dieser Space kann weg. In den Einstellungen unter „Tasten und Hilfe“ holen Sie ihn zurück.</p>`,330),
];
if(typeof module!=='undefined')module.exports={PAGES,PHOTOS:[]};
