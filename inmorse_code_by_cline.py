import tkinter as tk
from tkinter import messagebox
import random

MORSE_CODE_DICT = {
    'A': '.-', 'B': '-...', 'C': '-.-.', 'D': '-..', 'E': '.', 'F': '..-.',
    'G': '--.', 'H': '....', 'I': '..', 'J': '.---', 'K': '-.-', 'L': '.-..',
    'M': '--', 'N': '-.', 'O': '---', 'P': '.--.', 'Q': '--.-', 'R': '.-.',
    'S': '...', 'T': '-', 'U': '..-', 'V': '...-', 'W': '.--', 'X': '-..-',
    'Y': '-.--', 'Z': '--..',
    '1': '.----', '2': '..---', '3': '...--', '4': '....-', '5': '.....',
    '6': '-....', '7': '--...', '8': '---..', '9': '----.', '0': '-----',
    ' ': '/'
}

REVERSE_MORSE_DICT = {v: k for k, v in MORSE_CODE_DICT.items()}


class MorseArtilleryGame:
    def __init__(self, root):
        self.root = root
        self.root.title("In Morse Code - Artillery Game")
        self.root.geometry("1200x800")
        self.grid_size = 9
        self.small_grid_size = 10
        self.enemies = []
        self.create_ui()
        self.new_game()

    def create_ui(self):
        self.main_frame = tk.Frame(self.root)
        self.main_frame.pack(fill=tk.BOTH, expand=True)

        self.top_frame = tk.Frame(self.main_frame)
        self.top_frame.pack(fill=tk.X, padx=5, pady=5)

        self.instruction_label = tk.Label(self.top_frame, text="Enter Morse code coordinate:")
        self.instruction_label.pack(side=tk.LEFT)

        self.morse_entry = tk.Entry(self.top_frame, width=20)
        self.morse_entry.pack(side=tk.LEFT, padx=5)
        self.morse_entry.bind('<Return>', self.on_morse_enter)

        self.fire_button = tk.Button(self.top_frame, text="Fire", command=self.on_fire)
        self.fire_button.pack(side=tk.LEFT, padx=5)

        self.status_label = tk.Label(self.top_frame, text="Status: Ready")
        self.status_label.pack(side=tk.RIGHT)

        self.canvas_frame = tk.Frame(self.main_frame)
        self.canvas_frame.pack(fill=tk.BOTH, expand=True, padx=5, pady=5)

        self.canvas = tk.Canvas(self.canvas_frame, bg="white")
        self.canvas.pack(fill=tk.BOTH, expand=True)
        self.canvas.bind('<Configure>', self.on_canvas_resize)

        self.restart_button = tk.Button(self.main_frame, text="Restart", command=self.new_game)
        self.exit_button = tk.Button(self.main_frame, text="Exit", command=self.root.quit)

    def new_game(self):
        self.enemies = []
        self.canvas.delete("all")
        self.spawn_enemies(5)
        self.draw_map()

    def draw_map(self):
        canvas_width = self.canvas.winfo_width() or 800
        canvas_height = self.canvas.winfo_height() or 600

        large_cell_width = canvas_width / self.grid_size
        large_cell_height = canvas_height / self.grid_size
        small_cell_width = large_cell_width / self.small_grid_size
        small_cell_height = large_cell_height / self.small_grid_size

        for large_row in range(self.grid_size):
            label_x = large_row * large_cell_width + large_cell_width / 2
            self.canvas.create_text(label_x, 10, text=chr(65 + large_row), fill="black", font=("Arial", 8, "bold"))

            for large_col in range(self.grid_size):
                label_y = large_col * large_cell_height + large_cell_height / 2
                self.canvas.create_text(10, label_y, text=str(large_col + 1), fill="black", font=("Arial", 8, "bold"))

                for small_row in range(self.small_grid_size):
                    for small_col in range(self.small_grid_size):
                        x1 = large_col * large_cell_width + small_col * small_cell_width
                        y1 = large_row * large_cell_height + small_row * small_cell_height
                        x2 = x1 + small_cell_width
                        y2 = y1 + small_cell_height

                        color = "white"
                        for enemy in self.enemies:
                            if enemy[0] == large_row and enemy[1] == large_col and enemy[2] == small_row and enemy[3] == small_col:
                                color = enemy[4]
                                break

                        self.canvas.create_rectangle(x1, y1, x2, y2, outline="black", fill=color)

                        if color == "red":
                            dot_x = x1 + small_cell_width / 2
                            dot_y = y1 + small_cell_height / 2
                            radius = min(small_cell_width, small_cell_height) / 4
                            self.canvas.create_oval(dot_x - radius, dot_y - radius, dot_x + radius, dot_y + radius, fill="red")

        for i in range(self.grid_size + 1):
            x = i * large_cell_width
            self.canvas.create_line(x, 0, x, canvas_height, fill="black")
            y = i * large_cell_height
            self.canvas.create_line(0, y, canvas_width, y, fill="black")

    def morse_to_char(self, morse_code):
        return REVERSE_MORSE_DICT.get(morse_code.upper(), None)

    def on_morse_enter(self, event):
        morse = self.morse_entry.get().strip()
        if not morse:
            return

        char = self.morse_to_char(morse)
        if char is None:
            self.status_label.config(text="Status: Invalid Morse code!")
            self.morse_entry.delete(0, tk.END)
            return

        char_upper = char.upper()
        letter_index = ord(char_upper) - ord('A')

        # Large grid: row = letter_index % 9, col = letter_index // 9
        large_row = letter_index % self.grid_size
        large_col = letter_index // self.grid_size

        # Small grid: map letter to small grid position (1-10)
        small_row = (letter_index % 10) + 1
        small_col = (letter_index // 10) % 10 + 1

        # Check if there's an enemy at this position
        hit_enemy = None
        for enemy in self.enemies:
            if enemy[0] == large_row and enemy[1] == large_col and enemy[2] == small_row - 1 and enemy[3] == small_col - 1:
                hit_enemy = enemy
                break

        if hit_enemy:
            hit_enemy[4] = "gray"
            self.status_label.config(text="Status: Hit! Enemy at Large({},{}) Small({},{})".format(chr(65+large_row), large_col+1, small_row, small_col))

            all_gray = all(enemy[4] == "gray" for enemy in self.enemies)
            if all_gray:
                self.end_game("win")
        else:
            self.status_label.config(text="Status: Miss! Enemy moves randomly.")
            self.move_enemies_randomly()

            remaining_red = sum(1 for e in self.enemies if e[4] == "red")
            if remaining_red == 0:
                self.end_game("win")

        self.draw_map()
        self.morse_entry.delete(0, tk.END)

    def move_enemies_randomly(self):
        for enemy in self.enemies:
            if enemy[4] == "red":
                direction = random.choice(['up', 'down', 'left', 'right', 'stay'])
                if direction == 'up' and enemy[0] > 0:
                    enemy[0] -= 1
                elif direction == 'down' and enemy[0] < self.grid_size - 1:
                    enemy[0] += 1
                elif direction == 'left' and enemy[1] > 0:
                    enemy[1] -= 1
                elif direction == 'right' and enemy[1] < self.grid_size - 1:
                    enemy[1] += 1

    def end_game(self, result):
        self.morse_entry.config(state=tk.DISABLED)
        if result == "win":
            message = "Congratulations! All enemies destroyed!"
            self.status_label.config(text="Status: You Win!")
        else:
            message = "Game Over!"
            self.status_label.config(text="Status: Game Over!")

        self.restart_button.pack(pady=10)
        self.exit_button.pack(pady=10)
        messagebox.showinfo("Game Over", message + "\n\nEnemies were at various positions on the map.")

    def restart_game(self):
        self.restart_button.pack_forget()
        self.exit_button.pack_forget()
        self.morse_entry.config(state=tk.NORMAL)
        self.new_game()

    def spawn_enemies(self, count):
        for _ in range(count):
            large_row = random.randint(0, self.grid_size - 1)
            large_col = random.randint(0, self.grid_size - 1)
            small_row = random.randint(0, self.small_grid_size - 1)
            small_col = random.randint(0, self.small_grid_size - 1)
            if (large_row, large_col, small_row, small_col) not in [(e[0], e[1], e[2], e[3]) for e in self.enemies]:
                self.enemies.append([large_row, large_col, small_row, small_col, "red"])
        self.restart_button.pack_forget()
        self.exit_button.pack_forget()