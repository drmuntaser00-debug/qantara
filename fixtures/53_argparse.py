import argparse

parser = argparse.ArgumentParser()
parser.add_argument("--name", default="world")
parser.add_argument("--count", type=int, default=2)
parser.add_argument("--ratio", type=float, default=1.5)
parser.add_argument("--verbose", action="store_true")

args = parser.parse_args()
print(args.name)
print(args.count * 3)
print(f"{args.ratio:.2f}")
if args.verbose:
    print("verbose on")
else:
    print("verbose off")
