// Public Korean presets checked against the vendor's published voice library.
// Own stable IDs survive a later speech provider replacement. The operator maps
// them to a provider voice; they are independent of character/personality tone.
export const voicePresets=[
  {id:'ko-yeji',name:'������',name_en:'Yeji',description:'������������ ������������ ���������',voice:'1a602be4-3b57-4bef-a270-dfa5efed0541'},
  {id:'ko-taehyun',name:'������',name_en:'Taehyun',description:'��������� ������ ���������',voice:'e1717dc3-b87b-4720-aa7f-b6db290e0609'},
  {id:'ko-yuna',name:'������',name_en:'Yuna',description:'������ ��������� ���������',voice:'cac92886-4b7c-4bc1-a524-e0f79c0381be'}
];
export const defaultVoicePreset='ko-yeji';
export const publicVoicePresets=()=>voicePresets.map(({voice,...presentation})=>presentation);
export const voiceBindings=()=>Object.fromEntries(voicePresets.map(preset=>[preset.id,preset.voice]));
