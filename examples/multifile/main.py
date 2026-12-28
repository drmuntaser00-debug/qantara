from report import describe_all
import geometry


def main():
    print("Qantara multi-file example")
    describe_all([2, 3, 4], 5)
    print("done", geometry.square_area(3))


if __name__ == "__main__":
    main()
