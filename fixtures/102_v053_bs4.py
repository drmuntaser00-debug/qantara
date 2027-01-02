from bs4 import BeautifulSoup

html = '<!DOCTYPE html><html><head><title>Books &amp; More</title></head><body><div id="main" class="content wide"><h1 class="title">Library</h1><p class="item">Alpha <b>One</b></p><p class="item special">Beta &lt;2&gt;</p><ul id="list"><li class="row"><a href="/a" class="link" data-id="1">First</a></li><li class="row"><a href="/b" data-id="2">Second</a></li><li class="row"><a href="/c" class="link" data-id="3">Third</a></li></ul><img src="cover.png" alt="cover"><p class="note">Line<br>Break</p><!-- hidden comment --><script>var x = 1 < 2;</script></div></body></html>'

soup = BeautifulSoup(html, "html.parser")
print(soup.title.get_text())
print(soup.title.string)
print(soup.find("h1").name)
print(soup.find("h1").text)
main_div = soup.find("div", id="main")
print(main_div["id"], main_div.has_attr("class"), main_div.has_attr("data-x"))
print(soup.find("a", href=True).get_text())
print(soup.find("a", href="/b").text)
print(soup.find("a", class_="link").get("data-id"))
print(soup.find("img").name, soup.find("img").get("src"))
print(soup.find("p", class_="note").get_text())
print(len(soup.find_all("p")))
for p in soup.find_all("p", class_="item"):
    print("P:", p.get_text())
for a in soup.find_all("a", href=True):
    print(a["href"], a.text)
print(len(soup.select("div p")))
print(len(soup.select(".row")))
print(soup.select_one("#list .link").get_text())
print(soup.select_one("div.content h1.title").text)
print(soup.select_one("p.special").get_text())
list_u = soup.select_one("#list")
print(list_u.has_attr("id"), list_u.has_attr("data-x"))
print(soup.find("script").string)
print(soup.find("script").name)
print("OK")
