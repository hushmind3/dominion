export function Brand({size}:{size?:number}){
  return <span className="mark" style={size?{width:size,height:size,fontSize:Math.round(size*.7)}:undefined}>◈</span>;
}
