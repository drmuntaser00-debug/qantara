import sys
import os.path
print(len(sys.argv) >= 1)
print(os.path.join("a", "b"))
print(os.path.join("a/", "b"))
print(os.path.basename("/tmp/data/file.txt"))
print(os.path.basename("file.txt"))
print(os.path.exists("definitely_missing_xyz.txt"))
print(os.path.exists("."))
sys.exit(0)
