import os
os.makedirs("q_os_dir", exist_ok=True)
with open("q_os_dir/a.txt", "w") as f:
    f.write("a")
with open("q_os_dir/b.txt", "w") as f:
    f.write("b")
print(sorted(os.listdir("q_os_dir")))
print(os.path.exists("q_os_dir/a.txt"))
os.remove("q_os_dir/a.txt")
print(sorted(os.listdir("q_os_dir")))
print(len(os.getcwd()) > 0)
