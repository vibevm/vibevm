
document.querySelectorAll(".install").forEach(function(b){
  b.addEventListener("click",function(){
    var t=b.dataset.copy,em=b.querySelector("em");
    function ok(){b.classList.add("done");em.textContent=b.dataset.done;setTimeout(function(){b.classList.remove("done");em.textContent=b.dataset.label},1600)}
    if(navigator.clipboard&&window.isSecureContext){navigator.clipboard.writeText(t).then(ok,ok)}
    else{var a=document.createElement("textarea");a.value=t;document.body.appendChild(a);a.select();try{document.execCommand("copy")}catch(e){}a.remove();ok()}
  });
});
if("IntersectionObserver" in window){
  var io=new IntersectionObserver(function(es){es.forEach(function(e){if(e.isIntersecting){e.target.classList.add("in");io.unobserve(e.target)}})},{rootMargin:"0px 0px -8% 0px"});
  document.querySelectorAll(".rise").forEach(function(el){io.observe(el)});
}else{document.querySelectorAll(".rise").forEach(function(el){el.classList.add("in")})}
var sd=document.querySelector(".side details");
if(sd&&window.matchMedia("(max-width:820px)").matches){sd.removeAttribute("open")}
